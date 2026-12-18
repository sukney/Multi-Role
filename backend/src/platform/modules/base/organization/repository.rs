//! 平台部门持久化与数据范围解析。

use super::models::org;
use crate::platform::modules::base::authorization::models::{role, role_org, user_role};
use crate::platform::modules::base::identity::models::platform_user;
use crate::shared::data_scope::{subtree_ids, DataAccess, DataScope, OrgNode};
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};

/// 解析用户最终数据范围。部门树从缓存读取，避免每个请求都全表扫描 `orgs`。
pub async fn access_for_user(
    state: &AppState,
    user: &platform_user::Model,
) -> AppResult<DataAccess> {
    if user.role == "super_admin" {
        return Ok(DataAccess {
            all: true,
            ..Default::default()
        });
    }
    let db = &state.public_db;
    let role_ids = user_role::Entity::find()
        .filter(user_role::Column::UserId.eq(user.id))
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.role_id)
        .collect::<Vec<_>>();
    let roles = if role_ids.is_empty() {
        Vec::new()
    } else {
        role::Entity::find()
            .filter(role::Column::Id.is_in(role_ids.clone()))
            .filter(role::Column::Enabled.eq(true))
            .all(db)
            .await?
    };
    let custom = if role_ids.is_empty() {
        Vec::new()
    } else {
        role_org::Entity::find()
            .filter(role_org::Column::RoleId.is_in(role_ids))
            .all(db)
            .await?
    };
    let nodes = super::cache::org_nodes(state).await?;
    let mut custom_by_role = std::collections::HashMap::<i64, Vec<i64>>::new();
    for row in custom {
        custom_by_role
            .entry(row.role_id)
            .or_default()
            .push(row.org_id);
    }
    let scopes = roles
        .into_iter()
        .map(|row| {
            (
                DataScope::parse(&row.data_scope).unwrap_or(DataScope::All),
                custom_by_role.remove(&row.id).unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    Ok(DataAccess::resolve(user.id, user.org_id, &scopes, &nodes))
}

pub async fn all_nodes<C: ConnectionTrait>(db: &C) -> AppResult<Vec<OrgNode>> {
    Ok(org::Entity::find()
        .all(db)
        .await?
        .into_iter()
        .map(|model| OrgNode {
            id: model.id,
            parent_id: model.parent_id,
        })
        .collect())
}

/// 列出可分配的部门
pub async fn assignable<C: ConnectionTrait>(
    db: &C,
    root: Option<i64>,
) -> AppResult<Vec<org::Model>> {
    let Some(root) = root else {
        return Ok(Vec::new());
    };
    let models = org::Entity::find().all(db).await?;
    let nodes = models
        .iter()
        .map(|model| OrgNode {
            id: model.id,
            parent_id: model.parent_id,
        })
        .collect::<Vec<_>>();
    let allowed = subtree_ids(root, &nodes);
    Ok(models
        .into_iter()
        .filter(|model| allowed.contains(&model.id))
        .collect())
}

pub async fn ensure_user_org<C: ConnectionTrait>(
    db: &C,
    access: &DataAccess,
    id: Option<i64>,
    old_id: Option<i64>,
) -> AppResult<()> {
    if let Some(id) = id {
        let model = get_org(db, access, id).await?;
        if !model.enabled && old_id != Some(id) {
            return Err(AppError::Validation("停用部门不能作为用户所属部门".into()));
        }
    }
    Ok(())
}

pub async fn ensure_assignable_user_org<C: ConnectionTrait>(
    db: &C,
    actor_id: Option<i64>,
    id: Option<i64>,
) -> AppResult<()> {
    let id = id.ok_or_else(|| AppError::Validation("部门不能为空".into()))?;
    let root =
        actor_id.ok_or_else(|| AppError::Validation("当前帐号未设置部门，无法新增用户".into()))?;
    let models = assignable(db, Some(root)).await?;
    let model = models
        .into_iter()
        .find(|model| model.id == id)
        .ok_or_else(|| AppError::Validation("只能选择当前部门及其下级部门".into()))?;
    if !model.enabled {
        return Err(AppError::Validation("停用部门不能作为用户所属部门".into()));
    }
    Ok(())
}

/// 获取部门
pub async fn get_org<C: ConnectionTrait>(
    db: &C,
    access: &DataAccess,
    id: i64,
) -> AppResult<org::Model> {
    let model = org::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| AppError::NotFound("部门不存在".into()))?;
    ensure_visible(access, id)?;
    Ok(model)
}

/// 确保角色数据范围中的部门是否启用
pub async fn ensure_role_orgs<C: ConnectionTrait>(
    db: &C,
    ids: &[i64],
    old_ids: &[i64],
) -> AppResult<()> {
    for id in ids {
        let model = org::Entity::find_by_id(*id)
            .one(db)
            .await?
            .ok_or_else(|| AppError::Validation(format!("部门不存在: {id}")))?;
        if !model.enabled && !old_ids.contains(id) {
            return Err(AppError::Validation(format!(
                "停用部门不能作为角色数据范围: {id}"
            )));
        }
    }
    Ok(())
}
/// 确保部门可见
pub fn ensure_visible(access: &DataAccess, id: i64) -> AppResult<()> {
    if access.allows_org(id) {
        Ok(())
    } else {
        Err(AppError::Forbidden("无权访问该部门".into()))
    }
}

/// 确保用户可见
pub fn ensure_user_visible(access: &DataAccess, user: &platform_user::Model) -> AppResult<()> {
    if access.allows_user(user.id, user.org_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden("无权访问该用户".into()))
    }
}
