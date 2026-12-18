//! 平台用户持久化；列表的角色和部门关系批量加载，避免 N+1。

use super::models::platform_user;
use crate::platform::modules::base::authorization::{models as rbac, repository as authorization};
use crate::platform::modules::base::organization::models::org;
use crate::shared::errors::AppResult;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect};

pub async fn role_views_by_user<C: ConnectionTrait>(
    db: &C,
    users: &[platform_user::Model],
) -> AppResult<
    std::collections::HashMap<
        i64,
        Vec<crate::platform::modules::base::authorization::service::RoleView>,
    >,
> {
    let ids = users.iter().map(|user| user.id).collect::<Vec<_>>();
    let bindings = authorization::role_ids_for_users(db, &ids).await?;
    let role_ids = bindings
        .iter()
        .map(|binding| binding.role_id)
        .collect::<Vec<_>>();
    let roles = authorization::roles_by_ids(db, &role_ids)
        .await?
        .into_iter()
        .map(crate::platform::modules::base::authorization::service::RoleView::from)
        .collect::<Vec<_>>();
    let mut result = std::collections::HashMap::new();
    for binding in bindings {
        if let Some(role) = roles.iter().find(|role| role.id == binding.role_id) {
            result
                .entry(binding.user_id)
                .or_insert_with(Vec::new)
                .push(role.clone());
        }
    }
    Ok(result)
}

pub async fn org_names<C: ConnectionTrait>(
    db: &C,
    users: &[platform_user::Model],
) -> AppResult<std::collections::HashMap<i64, String>> {
    let ids = users
        .iter()
        .filter_map(|user| user.org_id)
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    Ok(org::Entity::find()
        .filter(org::Column::Id.is_in(ids))
        .all(db)
        .await?
        .into_iter()
        .map(|model| (model.id, model.name))
        .collect())
}

pub async fn find_by_id<C: ConnectionTrait>(db: &C, id: i64) -> AppResult<platform_user::Model> {
    platform_user::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or_else(|| crate::shared::errors::AppError::NotFound("用户不存在".into()))
}

pub async fn find_by_id_for_update<C: ConnectionTrait>(
    db: &C,
    id: i64,
) -> AppResult<platform_user::Model> {
    platform_user::Entity::find_by_id(id)
        .lock(sea_orm::sea_query::LockType::Update)
        .one(db)
        .await?
        .ok_or_else(|| crate::shared::errors::AppError::NotFound("用户不存在".into()))
}

pub async fn ensure_unique<C: ConnectionTrait>(
    db: &C,
    username: &str,
    email: Option<&str>,
    phone: Option<&str>,
    exclude: Option<i64>,
) -> AppResult<()> {
    let mut query =
        platform_user::Entity::find().filter(platform_user::Column::Username.eq(username));
    if let Some(id) = exclude {
        query = query.filter(platform_user::Column::Id.ne(id));
    }
    if query.one(db).await?.is_some() {
        return Err(crate::shared::errors::AppError::Validation(
            "用户名已存在".into(),
        ));
    }
    if let Some(email) = email {
        let mut query =
            platform_user::Entity::find().filter(platform_user::Column::Email.eq(email));
        if let Some(id) = exclude {
            query = query.filter(platform_user::Column::Id.ne(id));
        }
        if query.one(db).await?.is_some() {
            return Err(crate::shared::errors::AppError::Validation(
                "邮箱已存在".into(),
            ));
        }
    }
    if let Some(phone) = phone {
        let mut query =
            platform_user::Entity::find().filter(platform_user::Column::Phone.eq(phone));
        if let Some(id) = exclude {
            query = query.filter(platform_user::Column::Id.ne(id));
        }
        if query.one(db).await?.is_some() {
            return Err(crate::shared::errors::AppError::Validation(
                "手机号已存在".into(),
            ));
        }
    }
    Ok(())
}

pub async fn delete_user_roles<C: ConnectionTrait>(db: &C, id: i64) -> AppResult<()> {
    rbac::user_role::Entity::delete_many()
        .filter(rbac::user_role::Column::UserId.eq(id))
        .exec(db)
        .await?;
    Ok(())
}
