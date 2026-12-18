//! 平台部门业务编排与事务边界。

use super::models::org;
use super::repository;
use crate::platform::modules::base::authorization::models::role_org;
use crate::platform::modules::base::identity::models::platform_user;
use crate::shared::data_scope::{DataAccess, OrgNode};
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::query::PageQuery;
use crate::shared::response::{OperationAudit, ValidateRequest};
use sea_orm::sea_query::LockType;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub use repository::{access_for_user, ensure_role_orgs, ensure_user_org, ensure_user_visible};

#[axboot_entity_meta::model_meta(scope = "platform", resource = "orgs")]
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OrgView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    #[serde(with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub parent_id: Option<i64>,

    pub nature: Option<String>,

    pub name: String,
    pub code: String,
    pub sort: i32,
    pub remark: String,
    pub enabled: bool,
    pub created_at: chrono::NaiveDateTime,
}

impl From<org::Model> for OrgView {
    fn from(value: org::Model) -> Self {
        Self {
            id: value.id,
            parent_id: value.parent_id,
            nature: value.nature,
            name: value.name,
            code: value.code,
            sort: value.sort,
            remark: value.remark,
            enabled: value.enabled,
            created_at: value.created_at,
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "orgs")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct OrgRequest {
    /// 部门名称
    #[schema(required = true, min_length = 1, max_length = 100, example = "公司")]
    pub name: String,
    /// 部门编码
    #[schema(required = true, min_length = 1, max_length = 100, example = "company")]
    pub code: String,

    /// 部门性质
    #[schema(max_length = 30)]
    pub nature: Option<String>,

    /// 父部门 ID
    #[serde(default, with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub sort: Option<i32>,
    /// 部门备注
    #[serde(default)]
    #[schema(max_length = 255)]
    pub remark: Option<String>,
    /// 是否启用
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl OrgRequest {
    fn validate(&self) -> AppResult<()> {
        self.validate_schema()
    }
}

impl ValidateRequest for OrgRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate()
    }
}

pub async fn list_orgs(
    db: &DatabaseConnection,
    access: &DataAccess,
    q: &PageQuery,
) -> AppResult<Vec<OrgView>> {
    let mut query = org::Entity::find();
    query = query.filter(crate::data_access_org_condition!(access, org::Column::Id));
    let query = crate::shared::query::apply_default_order(query, q, |query| {
        query
            .order_by_asc(org::Column::Sort)
            .order_by_asc(org::Column::Name)
    });
    // 部门列表承担组织树职责，必须返回完整可见集合，不能按默认 20 条截断。
    Ok(query
        .all(db)
        .await?
        .into_iter()
        .map(OrgView::from)
        .collect())
}

/// 列出可分配的部门（全部从部门缓存计算，不再回源 `orgs`）。
pub async fn list_assignable_orgs(
    state: &AppState,
    actor_org_id: Option<i64>,
    access: &DataAccess,
) -> AppResult<Vec<OrgView>> {
    // 全量数据权限的账号（如平台管理员）本身可能不挂部门，仍应能选择任意部门。
    let mut models = if access.all {
        super::cache::all_orgs(state).await?
    } else {
        super::cache::assignable_orgs(state, actor_org_id).await?
    };
    models.sort_by(|a, b| a.sort.cmp(&b.sort).then_with(|| a.name.cmp(&b.name)));
    Ok(models.into_iter().map(OrgView::from).collect())
}

pub async fn get_org(
    db: &DatabaseConnection,
    access: &DataAccess,
    id: i64,
) -> AppResult<org::Model> {
    repository::get_org(db, access, id).await
}

fn normalize_nature(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub async fn create_org(
    state: &AppState,
    access: &DataAccess,
    req: OrgRequest,
) -> AppResult<OrgView> {
    req.validate()?;
    let db = &state.public_db;
    let txn = db.begin().await?;
    lock_org_tree(&txn).await?;
    ensure_parent(&txn, access, req.parent_id, None).await?;
    ensure_code_unique(&txn, &req.code, None).await?;
    let now = chrono::Utc::now().naive_utc();
    let model = org::ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        parent_id: Set(req.parent_id),
        name: Set(req.name.trim().into()),
        code: Set(req.code.trim().into()),
        sort: Set(req.sort.unwrap_or(0)),
        nature: Set(normalize_nature(req.nature)),
        remark: Set(req.remark.unwrap_or_default().trim().into()),
        enabled: Set(req.enabled.unwrap_or(true)),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await
    .map_err(|error| AppError::write_conflict(error, "部门编码已存在", "上级部门不存在"))?;
    txn.commit().await?;
    super::cache::invalidate(state).await;
    Ok(model.into())
}

pub async fn update_org(
    state: &AppState,
    access: &DataAccess,
    id: i64,
    req: OrgRequest,
) -> AppResult<(OrgView, OperationAudit)> {
    req.validate()?;
    let db = &state.public_db;
    let txn = db.begin().await?;
    lock_org_tree(&txn).await?;
    let existing = get_org_for_update(&txn, access, id).await?;
    ensure_parent(&txn, access, req.parent_id, existing.parent_id).await?;
    ensure_code_unique(&txn, &req.code, Some(id)).await?;
    let nodes = repository::all_nodes(&txn).await?;
    if req
        .parent_id
        .is_some_and(|parent| creates_cycle(id, parent, &nodes))
    {
        return Err(AppError::Validation(
            "不能把部门移动到自己的子部门下".into(),
        ));
    }
    let mut active: org::ActiveModel = existing.clone().into();
    active.parent_id = Set(req.parent_id);
    active.name = Set(req.name.trim().into());
    active.code = Set(req.code.trim().into());
    active.nature = Set(normalize_nature(req.nature));
    active.sort = Set(req.sort.unwrap_or(existing.sort));
    active.remark = Set(req.remark.unwrap_or_default().trim().into());
    active.enabled = Set(req.enabled.unwrap_or(existing.enabled));
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    let model = active
        .update(&txn)
        .await
        .map_err(|error| AppError::write_conflict(error, "部门编码已存在", "上级部门不存在"))?;
    txn.commit().await?;
    super::cache::invalidate(state).await;
    Ok((
        model.clone().into(),
        OperationAudit::between(&existing, &model),
    ))
}

pub async fn delete_org(
    state: &AppState,
    access: &DataAccess,
    id: i64,
) -> AppResult<OperationAudit> {
    let db = &state.public_db;
    let txn = db.begin().await?;
    lock_org_tree(&txn).await?;
    let target = get_org_for_update(&txn, access, id).await?;
    if org::Entity::find()
        .filter(org::Column::ParentId.eq(id))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("请先删除子部门".into()));
    }
    if platform_user::Entity::find()
        .filter(platform_user::Column::OrgId.eq(id))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("部门下仍有用户，不能删除".into()));
    }
    role_org::Entity::delete_many()
        .filter(role_org::Column::OrgId.eq(id))
        .exec(&txn)
        .await?;
    org::Entity::delete_by_id(id)
        .exec(&txn)
        .await
        .map_err(|error| AppError::relation_conflict(error, "部门仍被用户或其他部门引用"))?;
    txn.commit().await?;
    super::cache::invalidate(state).await;
    Ok(OperationAudit::deleted(&target))
}

async fn lock_org_tree<C: ConnectionTrait>(db: &C) -> AppResult<()> {
    db.execute_raw(sea_orm::Statement::from_string(
        sea_orm::DbBackend::Postgres,
        "SELECT pg_advisory_xact_lock(852451900)",
    ))
    .await?;
    Ok(())
}

async fn get_org_for_update<C: ConnectionTrait>(
    db: &C,
    access: &DataAccess,
    id: i64,
) -> AppResult<org::Model> {
    let model = org::Entity::find_by_id(id)
        .lock(LockType::Update)
        .one(db)
        .await?
        .ok_or_else(|| AppError::NotFound("部门不存在".into()))?;
    repository::ensure_visible(access, id)?;
    Ok(model)
}

async fn ensure_parent<C: ConnectionTrait>(
    db: &C,
    access: &DataAccess,
    id: Option<i64>,
    old_id: Option<i64>,
) -> AppResult<()> {
    if let Some(id) = id {
        let model = repository::get_org(db, access, id).await?;
        if !model.enabled && old_id != Some(id) {
            return Err(AppError::Validation("停用部门不能作为上级部门".into()));
        }
    }
    Ok(())
}

async fn ensure_code_unique<C: ConnectionTrait>(
    db: &C,
    code: &str,
    exclude: Option<i64>,
) -> AppResult<()> {
    let mut query = org::Entity::find().filter(org::Column::Code.eq(code.trim()));
    if let Some(id) = exclude {
        query = query.filter(org::Column::Id.ne(id));
    }
    if query.one(db).await?.is_some() {
        return Err(AppError::Validation("部门编码已存在".into()));
    }
    Ok(())
}

pub(crate) fn creates_cycle(id: i64, parent: i64, nodes: &[OrgNode]) -> bool {
    let mut current = Some(parent);
    while let Some(node_id) = current {
        if node_id == id {
            return true;
        }
        current = nodes
            .iter()
            .find(|node| node.id == node_id)
            .and_then(|node| node.parent_id);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn org_request_rejects_overlong_fields() {
        let req = OrgRequest {
            name: "部".repeat(101),
            code: "code".into(),
            nature: None,
            parent_id: None,
            sort: None,
            remark: Some("备注".repeat(256)),
            enabled: None,
        };
        assert!(req.validate().is_err());
    }
    #[test]
    fn detects_self_and_descendant_cycles() {
        let nodes = vec![
            OrgNode {
                id: 1,
                parent_id: None,
            },
            OrgNode {
                id: 2,
                parent_id: Some(1),
            },
            OrgNode {
                id: 3,
                parent_id: Some(2),
            },
        ];
        assert!(creates_cycle(1, 1, &nodes));
        assert!(creates_cycle(1, 3, &nodes));
        assert!(!creates_cycle(2, 1, &nodes));
    }
}
