//! 平台角色、菜单及关联关系的 SeaORM 持久化。

use super::models::{menu, role, role_menu, role_org, user_role};
use crate::shared::errors::{AppError, AppResult};
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

pub async fn role_ids_for_users<C: ConnectionTrait>(
    db: &C,
    user_ids: &[i64],
) -> AppResult<Vec<user_role::Model>> {
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(user_role::Entity::find()
        .filter(user_role::Column::UserId.is_in(user_ids.to_vec()))
        .all(db)
        .await?)
}

pub async fn roles_by_ids<C: ConnectionTrait>(db: &C, ids: &[i64]) -> AppResult<Vec<role::Model>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(role::Entity::find()
        .filter(role::Column::Id.is_in(ids.to_vec()))
        .all(db)
        .await?)
}

pub async fn ensure_roles<C: ConnectionTrait>(db: &C, ids: &[i64]) -> AppResult<()> {
    let unique = ids
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    if unique.len() != ids.len() {
        return Err(crate::shared::errors::AppError::Validation(
            "角色 ID 不能重复".into(),
        ));
    }
    if ids.is_empty() {
        return Ok(());
    }
    let found = roles_by_ids_connection(db, ids).await?;
    if found.len() != ids.len() {
        return Err(crate::shared::errors::AppError::Validation(
            "角色不存在".into(),
        ));
    }
    Ok(())
}

async fn roles_by_ids_connection<C: ConnectionTrait>(
    db: &C,
    ids: &[i64],
) -> AppResult<Vec<role::Model>> {
    Ok(role::Entity::find()
        .filter(role::Column::Id.is_in(ids.to_vec()))
        .all(db)
        .await?)
}

pub async fn replace_user_roles<C: ConnectionTrait>(
    db: &C,
    user_id: i64,
    role_ids: Vec<i64>,
) -> AppResult<()> {
    ensure_roles(db, &role_ids).await?;
    user_role::Entity::delete_many()
        .filter(user_role::Column::UserId.eq(user_id))
        .exec(db)
        .await?;
    for role_id in role_ids {
        user_role::ActiveModel {
            user_id: Set(user_id),
            role_id: Set(role_id),
        }
        .insert(db)
        .await
        .map_err(|error| {
            AppError::relation_conflict(error, "关联的用户、角色、部门或菜单不存在")
        })?;
    }
    Ok(())
}

pub async fn replace_role_menus<C: ConnectionTrait>(
    db: &C,
    role_id: i64,
    mut menu_ids: Vec<i64>,
) -> AppResult<()> {
    menu_ids.sort_unstable();
    menu_ids.dedup();
    if !menu_ids.is_empty() {
        let matched = menu::Entity::find()
            .filter(menu::Column::Id.is_in(menu_ids.clone()))
            .filter(menu::Column::Scope.eq("platform"))
            .all(db)
            .await?;
        if matched.len() != menu_ids.len() {
            return Err(crate::shared::errors::AppError::Validation(
                "平台角色只能分配平台菜单".into(),
            ));
        }
    }
    role_menu::Entity::delete_many()
        .filter(role_menu::Column::RoleId.eq(role_id))
        .exec(db)
        .await?;
    for menu_id in menu_ids {
        role_menu::ActiveModel {
            role_id: Set(role_id),
            menu_id: Set(menu_id),
        }
        .insert(db)
        .await
        .map_err(|error| {
            AppError::relation_conflict(error, "关联的用户、角色、部门或菜单不存在")
        })?;
    }
    Ok(())
}

pub async fn replace_role_orgs<C: ConnectionTrait>(
    db: &C,
    role_id: i64,
    org_ids: Vec<i64>,
) -> AppResult<()> {
    role_org::Entity::delete_many()
        .filter(role_org::Column::RoleId.eq(role_id))
        .exec(db)
        .await?;
    for org_id in org_ids {
        role_org::ActiveModel {
            role_id: Set(role_id),
            org_id: Set(org_id),
        }
        .insert(db)
        .await
        .map_err(|error| {
            AppError::relation_conflict(error, "关联的用户、角色、部门或菜单不存在")
        })?;
    }
    Ok(())
}

pub async fn delete_role_relations<C: ConnectionTrait>(db: &C, role_id: i64) -> AppResult<()> {
    user_role::Entity::delete_many()
        .filter(user_role::Column::RoleId.eq(role_id))
        .exec(db)
        .await?;
    role_menu::Entity::delete_many()
        .filter(role_menu::Column::RoleId.eq(role_id))
        .exec(db)
        .await?;
    role_org::Entity::delete_many()
        .filter(role_org::Column::RoleId.eq(role_id))
        .exec(db)
        .await?;
    Ok(())
}
