//! 平台角色、菜单和权限计算；多步写入在同一事务中完成。

use super::models::{menu, role, role_menu, role_org, user_role};
use super::repository;
use crate::platform::modules::base::organization;
use crate::shared::data_scope::{DataAccess, DataScope, OrgNode};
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

#[axboot_entity_meta::model_meta(scope = "platform", resource = "roles")]
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RoleView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub name: String,
    pub code: String,
    pub description: String,
    pub data_scope: DataScope,
    pub enabled: bool,
    #[serde(with = "crate::shared::id_json::sequence")]
    #[schema(value_type = Vec<String>)]
    pub org_ids: Vec<i64>,
}

impl From<role::Model> for RoleView {
    fn from(value: role::Model) -> Self {
        Self {
            id: value.id,
            name: value.name,
            code: value.code,
            description: value.description,
            data_scope: DataScope::parse(&value.data_scope).unwrap_or(DataScope::All),
            enabled: value.enabled,
            org_ids: Vec::new(),
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MeView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    #[serde(with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub org_id: Option<i64>,
    pub username: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub roles: Vec<String>,
    pub enabled: bool,
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "roles")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct RoleRequest {
    /// 角色名称
    #[schema(
        required = true,
        min_length = 1,
        max_length = 100,
        example = "系统管理员"
    )]
    pub name: String,
    /// 角色编码
    #[schema(required = true, min_length = 1, max_length = 100, example = "admin")]
    pub code: String,
    /// 角色描述
    #[serde(default)]
    #[schema(max_length = 255)]
    pub description: Option<String>,
    #[serde(default)]
    pub data_scope: DataScope,
    /// 可见部门
    #[serde(default, with = "crate::shared::id_json::sequence")]
    #[schema(value_type = Vec<String>, max_items = 1000)]
    pub org_ids: Vec<i64>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl RoleRequest {
    fn validate(&self) -> AppResult<()> {
        self.validate_schema()?;
        if self.data_scope == DataScope::Custom && self.org_ids.is_empty() {
            return Err(AppError::Validation(
                "选择的部门可见必须至少选择一个部门".into(),
            ));
        }
        Ok(())
    }
}

impl ValidateRequest for RoleRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate()
    }
}

#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
pub struct IdsRequest {
    /// 标识
    #[serde(default, with = "crate::shared::id_json::sequence")]
    #[schema(value_type = Vec<String>, max_items = 1000)]
    pub ids: Vec<i64>,
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "menus")]
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MenuView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    #[serde(with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub parent_id: Option<i64>,
    pub name: String,
    pub code: String,
    pub scope: String,
    pub menu_type: String,
    pub perm_code: String,
    pub path: String,
    pub icon: String,
    pub sort: i32,
}

impl From<menu::Model> for MenuView {
    fn from(value: menu::Model) -> Self {
        Self {
            id: value.id,
            parent_id: value.parent_id,
            name: value.name,
            code: value.code,
            scope: value.scope,
            menu_type: value.menu_type,
            perm_code: value.perm_code,
            path: value.path,
            icon: value.icon,
            sort: value.sort,
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "menus")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct MenuRequest {
    /// 菜单名称
    #[schema(required = true, min_length = 1, max_length = 100)]
    pub name: String,
    /// 菜单编码
    #[schema(required = true, min_length = 1, max_length = 100)]
    pub code: String,
    /// 菜单归属：platform 平台端
    #[serde(default)]
    #[schema(max_length = 20)]
    pub scope: Option<String>,
    /// 前端路由路径
    #[serde(default)]
    #[schema(max_length = 200)]
    pub path: Option<String>,
    /// 图标名称
    #[serde(default)]
    #[schema(max_length = 100)]
    pub icon: Option<String>,
    #[serde(default)]
    pub sort: Option<i32>,
    #[serde(default, with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub parent_id: Option<i64>,
    /// 菜单类型：dir 目录 / menu 页面 / button 按钮
    #[serde(default)]
    #[schema(max_length = 20)]
    pub menu_type: Option<String>,
    /// 按钮权限标识（仅 button 类型使用）
    #[serde(default)]
    #[schema(max_length = 100)]
    pub perm_code: Option<String>,
}

impl ValidateRequest for MenuRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        if let Some(scope) = self.scope.as_deref() {
            if scope != "platform" {
                return Err(AppError::Validation("菜单归属只能是 platform".into()));
            }
        }
        if let Some(menu_type) = self.menu_type.as_deref() {
            if !matches!(menu_type, "dir" | "menu" | "button") {
                return Err(AppError::Validation(
                    "菜单类型只能是 dir/menu/button".into(),
                ));
            }
            if menu_type == "button"
                && self
                    .perm_code
                    .as_deref()
                    .unwrap_or_default()
                    .trim()
                    .is_empty()
            {
                return Err(AppError::Validation("按钮菜单必须填写权限标识".into()));
            }
        }
        Ok(())
    }
}

pub async fn list_roles(db: &DatabaseConnection, q: &PageQuery) -> AppResult<(Vec<RoleView>, u64)> {
    let query = crate::shared::query::apply_default_order(role::Entity::find(), q, |query| {
        query.order_by_asc(role::Column::Name)
    });
    let (rows, total) =
        crate::shared::query::paginate_select::<role::Entity, role::Column>(query, q, db).await?;
    Ok((
        hydrate_orgs(db, rows.into_iter().map(RoleView::from).collect()).await?,
        total,
    ))
}

/// 非全量数据权限的账号只能把角色授权到自己可见的部门，避免越权扩大范围。
fn ensure_role_orgs_visible(access: &DataAccess, req: &RoleRequest) -> AppResult<()> {
    if access.all || req.data_scope != DataScope::Custom {
        return Ok(());
    }
    if req.org_ids.iter().any(|org_id| !access.allows_org(*org_id)) {
        return Err(AppError::Validation(
            "选择的部门超出当前账号的数据权限范围".into(),
        ));
    }
    Ok(())
}

pub async fn create_role(
    db: &DatabaseConnection,
    req: RoleRequest,
    access: &DataAccess,
) -> AppResult<RoleView> {
    req.validate()?;
    ensure_role_orgs_visible(access, &req)?;
    let txn = db.begin().await?;
    let code = req.code.trim().to_string();
    if role::Entity::find()
        .filter(role::Column::Code.eq(&code))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("角色编码已存在".into()));
    }
    organization::ensure_role_orgs(&txn, &req.org_ids, &[]).await?;
    let now = chrono::Utc::now().naive_utc();
    let model = role::ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        name: Set(req.name.trim().into()),
        code: Set(code),
        description: Set(req.description.unwrap_or_default()),
        data_scope: Set(req.data_scope.as_str().into()),
        enabled: Set(req.enabled.unwrap_or(true)),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await
    .map_err(|error| AppError::unique_conflict(error, "角色编码已存在"))?;
    repository::replace_role_orgs(&txn, model.id, req.org_ids).await?;
    let response = hydrate_orgs(&txn, vec![model.into()]).await?.remove(0);
    txn.commit().await?;
    Ok(response)
}

pub async fn update_role(
    db: &DatabaseConnection,
    id: i64,
    req: RoleRequest,
    access: &DataAccess,
) -> AppResult<(RoleView, OperationAudit)> {
    req.validate()?;
    ensure_role_orgs_visible(access, &req)?;
    let txn = db.begin().await?;
    let existing = role::Entity::find_by_id(id)
        .lock(LockType::Update)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound("角色不存在".into()))?;
    if existing.code == "admin" && req.enabled == Some(false) {
        return Err(AppError::Validation("内置管理员角色不能停用".into()));
    }
    let code = req.code.trim().to_string();
    if role::Entity::find()
        .filter(role::Column::Code.eq(&code))
        .filter(role::Column::Id.ne(id))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("角色编码已存在".into()));
    }
    let old_ids = list_role_org_ids(&txn, id).await?;
    organization::ensure_role_orgs(&txn, &req.org_ids, &old_ids).await?;
    let mut active: role::ActiveModel = existing.clone().into();
    active.name = Set(req.name.trim().into());
    active.code = Set(code);
    active.description = Set(req.description.unwrap_or_default());
    active.data_scope = Set(req.data_scope.as_str().into());
    active.enabled = Set(req.enabled.unwrap_or(existing.enabled));
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    let model = active
        .update(&txn)
        .await
        .map_err(|error| AppError::unique_conflict(error, "角色编码已存在"))?;
    repository::replace_role_orgs(&txn, id, req.org_ids).await?;
    let response = hydrate_orgs(&txn, vec![model.clone().into()])
        .await?
        .remove(0);
    let audit = OperationAudit::between(&existing, &model);
    txn.commit().await?;
    Ok((response, audit))
}

pub async fn delete_role(db: &DatabaseConnection, id: i64) -> AppResult<OperationAudit> {
    let txn = db.begin().await?;
    let target = role::Entity::find_by_id(id)
        .lock(LockType::Update)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound("角色不存在".into()))?;
    repository::delete_role_relations(&txn, id).await?;
    role::Entity::delete_by_id(id).exec(&txn).await?;
    txn.commit().await?;
    Ok(OperationAudit::deleted(&target))
}

async fn hydrate_orgs<C: sea_orm::ConnectionTrait>(
    db: &C,
    mut roles: Vec<RoleView>,
) -> AppResult<Vec<RoleView>> {
    let ids = roles.iter().map(|item| item.id).collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(roles);
    }
    let rows = role_org::Entity::find()
        .filter(role_org::Column::RoleId.is_in(ids))
        .all(db)
        .await?;
    for item in &mut roles {
        item.org_ids = rows
            .iter()
            .filter(|row| row.role_id == item.id)
            .map(|row| row.org_id)
            .collect();
    }
    Ok(roles)
}

pub async fn list_role_org_ids<C: sea_orm::ConnectionTrait>(
    db: &C,
    id: i64,
) -> AppResult<Vec<i64>> {
    Ok(role_org::Entity::find()
        .filter(role_org::Column::RoleId.eq(id))
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.org_id)
        .collect())
}

pub async fn list_user_role_ids<C: sea_orm::ConnectionTrait>(
    db: &C,
    id: i64,
) -> AppResult<Vec<i64>> {
    Ok(user_role::Entity::find()
        .filter(user_role::Column::UserId.eq(id))
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.role_id)
        .collect())
}

pub async fn set_user_roles<C: sea_orm::ConnectionTrait>(
    db: &C,
    id: i64,
    ids: Vec<i64>,
) -> AppResult<()> {
    repository::replace_user_roles(db, id, ids).await
}

pub async fn roles_for_user<C: sea_orm::ConnectionTrait>(
    db: &C,
    id: i64,
) -> AppResult<Vec<RoleView>> {
    let ids = list_user_role_ids(db, id).await?;
    roles_by_ids(db, &ids).await
}

pub async fn roles_by_ids<C: sea_orm::ConnectionTrait>(
    db: &C,
    ids: &[i64],
) -> AppResult<Vec<RoleView>> {
    Ok(repository::roles_by_ids(db, ids)
        .await?
        .into_iter()
        .map(RoleView::from)
        .collect())
}

pub async fn list_menus(
    db: &DatabaseConnection,
    scope: Option<&str>,
    q: &PageQuery,
) -> AppResult<Vec<MenuView>> {
    let mut query = menu::Entity::find();
    if let Some(scope) = scope {
        query = query.filter(menu::Column::Scope.eq(scope));
    }
    let query = crate::shared::query::apply_default_order(query, q, |query| {
        query
            .order_by_asc(menu::Column::Sort)
            .order_by_asc(menu::Column::Name)
    });
    let query = crate::shared::query::prepare_select::<menu::Entity, menu::Column>(query, q)?;
    Ok(query
        .all(db)
        .await?
        .into_iter()
        .map(MenuView::from)
        .collect())
}

pub async fn create_menu(
    db: &DatabaseConnection,
    req: MenuRequest,
    default_scope: &str,
) -> AppResult<MenuView> {
    req.validate_request()?;
    validate_menu(&req, default_scope)?;
    let txn = db.begin().await?;
    lock_menu_tree(&txn).await?;
    let scope = req.scope.clone().unwrap_or_else(|| default_scope.into());
    let menu_type = req.menu_type.clone().unwrap_or_else(|| "menu".into());
    if menu_type == "button" && req.parent_id.is_none() {
        return Err(AppError::Validation("按钮菜单必须选择上级页面菜单".into()));
    }
    if let Some(parent_id) = req.parent_id {
        let parent = ensure_menu_parent(&txn, parent_id).await?;
        validate_parent_scope(&parent, &scope, &menu_type)?;
    }
    let code = req.code.trim().to_string();
    if menu::Entity::find()
        .filter(menu::Column::Code.eq(&code))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("菜单编码已存在".into()));
    }
    let now = chrono::Utc::now().naive_utc();
    let model = menu::ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        parent_id: Set(req.parent_id),
        name: Set(req.name.trim().into()),
        code: Set(code),
        scope: Set(scope),
        menu_type: Set(menu_type.clone()),
        perm_code: Set(if menu_type == "button" {
            req.perm_code.unwrap_or_default().trim().into()
        } else {
            String::new()
        }),
        path: Set(req.path.unwrap_or_default()),
        icon: Set(req.icon.unwrap_or_default()),
        sort: Set(req.sort.unwrap_or(0)),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await
    .map_err(|error| AppError::unique_conflict(error, "菜单编码已存在"))?;
    txn.commit().await?;
    Ok(model.into())
}

pub async fn update_menu(
    db: &DatabaseConnection,
    id: i64,
    req: MenuRequest,
) -> AppResult<(MenuView, OperationAudit)> {
    req.validate_request()?;
    let txn = db.begin().await?;
    lock_menu_tree(&txn).await?;
    let existing = menu::Entity::find_by_id(id)
        .lock(LockType::Update)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound("菜单不存在".into()))?;
    let code = req.code.trim().to_string();
    if menu::Entity::find()
        .filter(menu::Column::Code.eq(&code))
        .filter(menu::Column::Id.ne(id))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("菜单编码已存在".into()));
    }
    let scope = existing.scope.clone();
    if req
        .scope
        .as_deref()
        .is_some_and(|requested| requested != scope)
    {
        return Err(AppError::Validation("菜单归属不能修改".into()));
    }
    let menu_type = req
        .menu_type
        .clone()
        .unwrap_or_else(|| existing.menu_type.clone());
    if menu_type == "button" && req.parent_id.is_none() {
        return Err(AppError::Validation("按钮菜单必须选择上级页面菜单".into()));
    }
    if let Some(parent_id) = req.parent_id {
        if parent_id == id {
            return Err(AppError::Validation("父菜单不能是自己".into()));
        }
        let parent = ensure_menu_parent(&txn, parent_id).await?;
        validate_parent_scope(&parent, &scope, &menu_type)?;
        let nodes = menu::Entity::find()
            .all(&txn)
            .await?
            .into_iter()
            .map(|item| OrgNode {
                id: item.id,
                parent_id: item.parent_id,
            })
            .collect::<Vec<_>>();
        if creates_menu_cycle(id, parent_id, &nodes) {
            return Err(AppError::Validation(
                "不能把菜单移动到自己的子菜单下".into(),
            ));
        }
    }
    let perm_code = if menu_type == "button" {
        req.perm_code
            .clone()
            .map(|value| value.trim().into())
            .unwrap_or_else(|| existing.perm_code.clone())
    } else {
        String::new()
    };
    validate_menu_type(&menu_type, &perm_code)?;
    let mut active: menu::ActiveModel = existing.clone().into();
    active.parent_id = Set(req.parent_id);
    active.name = Set(req.name.trim().into());
    active.code = Set(code);
    active.menu_type = Set(menu_type);
    active.perm_code = Set(perm_code);
    active.path = Set(req.path.unwrap_or_default());
    active.icon = Set(req.icon.unwrap_or_default());
    active.sort = Set(req.sort.unwrap_or(0));
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    let model = active
        .update(&txn)
        .await
        .map_err(|error| AppError::write_conflict(error, "菜单编码已存在", "父菜单不存在"))?;
    txn.commit().await?;
    Ok((
        model.clone().into(),
        OperationAudit::between(&existing, &model),
    ))
}

async fn lock_menu_tree<C: ConnectionTrait>(db: &C) -> AppResult<()> {
    db.execute_raw(sea_orm::Statement::from_string(
        sea_orm::DbBackend::Postgres,
        "SELECT pg_advisory_xact_lock(852451901)",
    ))
    .await?;
    Ok(())
}

async fn ensure_menu_parent<C: ConnectionTrait>(db: &C, parent_id: i64) -> AppResult<menu::Model> {
    menu::Entity::find_by_id(parent_id)
        .lock(LockType::Update)
        .one(db)
        .await?
        .ok_or_else(|| AppError::Validation("父菜单不存在".into()))
}

fn validate_parent_scope(parent: &menu::Model, scope: &str, menu_type: &str) -> AppResult<()> {
    if parent.scope != scope {
        return Err(AppError::Validation("父菜单与当前菜单归属不一致".into()));
    }
    if menu_type == "button" && parent.menu_type != "menu" {
        return Err(AppError::Validation("按钮菜单的上级必须是页面菜单".into()));
    }
    Ok(())
}

fn creates_menu_cycle(
    id: i64,
    parent_id: i64,
    nodes: &[crate::shared::data_scope::OrgNode],
) -> bool {
    let mut current = Some(parent_id);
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

fn validate_menu(req: &MenuRequest, default_scope: &str) -> AppResult<()> {
    let scope = req.scope.as_deref().unwrap_or(default_scope);
    if scope != "platform" {
        return Err(AppError::Validation("菜单归属只能是 platform".into()));
    }
    validate_menu_type(
        &req.menu_type.clone().unwrap_or_else(|| "menu".into()),
        &req.perm_code.clone().unwrap_or_default(),
    )
}

fn validate_menu_type(menu_type: &str, perm_code: &str) -> AppResult<()> {
    if !matches!(menu_type, "dir" | "menu" | "button") {
        return Err(AppError::Validation(
            "菜单类型只能是 dir/menu/button".into(),
        ));
    }
    if menu_type == "button" {
        if perm_code.trim().is_empty() {
            return Err(AppError::Validation("按钮菜单必须填写权限标识".into()));
        }
        crate::shared::routes::validate_permission_code(perm_code.trim())
            .map_err(AppError::Validation)?;
    }
    Ok(())
}

pub async fn delete_menu(db: &DatabaseConnection, id: i64) -> AppResult<OperationAudit> {
    let txn = db.begin().await?;
    lock_menu_tree(&txn).await?;
    let target = menu::Entity::find_by_id(id)
        .lock(LockType::Update)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound("菜单不存在".into()))?;
    if menu::Entity::find()
        .filter(menu::Column::ParentId.eq(id))
        .one(&txn)
        .await?
        .is_some()
    {
        return Err(AppError::Validation("存在子菜单，请先删除子菜单".into()));
    }
    role_menu::Entity::delete_many()
        .filter(role_menu::Column::MenuId.eq(id))
        .exec(&txn)
        .await?;
    menu::Entity::delete_by_id(id).exec(&txn).await?;
    txn.commit().await?;
    Ok(OperationAudit::deleted(&target))
}

pub async fn list_role_menu_ids<C: sea_orm::ConnectionTrait>(
    db: &C,
    id: i64,
) -> AppResult<Vec<i64>> {
    Ok(role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.eq(id))
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.menu_id)
        .collect())
}

pub async fn set_role_menus(
    db: &DatabaseConnection,
    id: i64,
    ids: Vec<i64>,
) -> AppResult<OperationAudit> {
    let txn = db.begin().await?;
    role::Entity::find_by_id(id)
        .lock(LockType::Update)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound("角色不存在".into()))?;
    let old_ids = list_role_menu_ids(&txn, id).await?;
    repository::replace_role_menus(&txn, id, ids.clone()).await?;
    txn.commit().await?;
    Ok(OperationAudit::default().with_field(
        "ids",
        serde_json::json!(crate::shared::id_json::to_json_strings(&old_ids)),
        serde_json::json!(crate::shared::id_json::to_json_strings(&ids)),
    ))
}

pub async fn access_for_platform_user(
    db: &DatabaseConnection,
    user_id: i64,
) -> AppResult<(Vec<RoleView>, Vec<MenuView>, Vec<String>)> {
    let role_ids = list_user_role_ids(db, user_id).await?;
    let active_ids = if role_ids.is_empty() {
        Vec::new()
    } else {
        role::Entity::find()
            .filter(role::Column::Id.is_in(role_ids))
            .filter(role::Column::Enabled.eq(true))
            .all(db)
            .await?
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>()
    };
    let roles = roles_by_ids(db, &active_ids).await?;
    let models = menu_models_for_roles(db, &active_ids).await?;
    let (menus, permissions) = partition_menus(models);
    Ok((roles, menus, permissions))
}

async fn menu_models_for_roles(
    db: &DatabaseConnection,
    ids: &[i64],
) -> AppResult<Vec<menu::Model>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.is_in(ids.to_vec()))
        .all(db)
        .await?;
    let mut menu_ids = rows.into_iter().map(|row| row.menu_id).collect::<Vec<_>>();
    menu_ids.sort();
    menu_ids.dedup();
    if menu_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(menu::Entity::find()
        .filter(menu::Column::Id.is_in(menu_ids))
        .all(db)
        .await?)
}

fn partition_menus(models: Vec<menu::Model>) -> (Vec<MenuView>, Vec<String>) {
    let mut menus = Vec::new();
    let mut permissions = Vec::new();
    for model in models {
        if model.scope != "platform" {
            continue;
        }
        if model.menu_type == "button" {
            if !model.perm_code.trim().is_empty() {
                permissions.push(model.perm_code);
            }
        } else {
            menus.push(MenuView::from(model));
        }
    }
    menus.sort_by(|a, b| a.sort.cmp(&b.sort).then_with(|| a.name.cmp(&b.name)));
    menus.dedup_by(|a, b| a.id == b.id);
    permissions.sort();
    permissions.dedup();
    (menus, permissions)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn role_request_rejects_overlong_fields() {
        let req = RoleRequest {
            name: "角色".repeat(101),
            code: "role".into(),
            description: Some("描述".repeat(256)),
            data_scope: DataScope::All,
            org_ids: vec![],
            enabled: None,
        };
        assert!(req.validate().is_err());
    }
    #[test]
    fn menu_request_enforces_documented_length_limits() {
        let mut req = MenuRequest {
            name: "菜单".into(),
            code: "menu".into(),
            scope: Some("platform".into()),
            path: Some("/menu".into()),
            icon: None,
            sort: None,
            parent_id: None,
            menu_type: Some("menu".into()),
            perm_code: None,
        };
        assert!(req.validate_request().is_ok());

        req.path = Some("/".repeat(201));
        assert_eq!(
            match req.validate_request().unwrap_err() {
                AppError::Validation(message) => message,
                other => panic!("expected validation error, got {other:?}"),
            },
            "前端路由路径长度不能超过 200 个字符"
        );

        req.path = None;
        req.menu_type = Some("invalid".into());
        assert_eq!(
            match req.validate_request().unwrap_err() {
                AppError::Validation(message) => message,
                other => panic!("expected validation error, got {other:?}"),
            },
            "菜单类型只能是 dir/menu/button"
        );
    }

    #[test]
    fn button_parent_must_be_a_same_scope_page() {
        let now = chrono::Utc::now().naive_utc();
        let parent = |scope: &str, menu_type: &str| menu::Model {
            id: 1,
            parent_id: None,
            name: "父菜单".into(),
            code: "parent".into(),
            scope: scope.into(),
            menu_type: menu_type.into(),
            perm_code: String::new(),
            path: String::new(),
            icon: String::new(),
            sort: 0,
            created_at: now,
            updated_at: now,
        };

        assert!(validate_parent_scope(&parent("platform", "menu"), "platform", "button").is_ok());
        assert!(
            validate_parent_scope(&parent("department", "menu"), "platform", "button").is_err()
        );
        assert!(validate_parent_scope(&parent("platform", "dir"), "platform", "button").is_err());
        assert!(
            validate_parent_scope(&parent("platform", "button"), "platform", "button").is_err()
        );
    }

    #[test]
    fn button_permission_code_uses_route_constraints() {
        for code in ["user:read", "message2:send_all"] {
            assert!(validate_menu_type("button", code).is_ok());
        }
        for code in ["", "user", "User:read", "user:*", "user:read:extra"] {
            assert!(
                validate_menu_type("button", code).is_err(),
                "不应接受 {code:?}"
            );
        }
        assert!(validate_menu_type("menu", "ignored:code").is_ok());
    }

    #[test]
    fn platform_permissions_exclude_non_platform_buttons() {
        let now = chrono::Utc::now().naive_utc();
        let model = |id, scope: &str, kind: &str, perm: &str| menu::Model {
            id,
            parent_id: None,
            name: format!("menu-{id}"),
            code: format!("menu-{id}"),
            scope: scope.into(),
            menu_type: kind.into(),
            perm_code: perm.into(),
            path: String::new(),
            icon: String::new(),
            sort: 0,
            created_at: now,
            updated_at: now,
        };
        let (menus, permissions) = partition_menus(vec![
            model(1, "platform", "button", "platform_settings:edit"),
            model(2, "department", "button", "department_settings:edit"),
            model(3, "platform", "menu", ""),
        ]);
        assert_eq!(permissions, vec!["platform_settings:edit"]);
        assert_eq!(menus[0].id, 3);
    }
}
