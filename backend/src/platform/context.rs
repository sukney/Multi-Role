//! 平台请求级认证与权限上下文。
//!
//! 每个 HTTP 请求只在 `Parts.extensions` 中加载一次用户、角色、菜单、权限码和数据范围，
//! 避免同一请求的多个提取器重复查询数据库。

use crate::platform::modules::base::authorization::service;
use crate::platform::modules::base::identity::models::platform_user;
use crate::platform::modules::base::organization::service as organization;
use crate::shared::auth::{decode_platform_token, PlatformAuthUser};
use crate::shared::data_scope::DataAccess;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use axum::extract::{FromRequestParts, OptionalFromRequestParts};
use axum::http::header;
use axum::http::request::Parts;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use std::sync::Arc;

#[derive(Clone)]
pub struct PlatformRequestContext {
    pub auth: PlatformAuthUser,
    pub user: platform_user::Model,
    pub roles: Vec<service::RoleView>,
    pub menus: Vec<service::MenuView>,
    pub permissions: Vec<String>,
    pub access: DataAccess,
}

impl PlatformRequestContext {
    pub(crate) async fn load(parts: &mut Parts, state: &AppState) -> AppResult<Arc<Self>> {
        if let Some(context) = parts.extensions.get::<Arc<Self>>() {
            return Ok(context.clone());
        }
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or(AppError::Unauthorized)?;
        let claims = decode_platform_token(token, &state.config.auth)?;
        let user = platform_user::Entity::find()
            .filter(platform_user::Column::Username.eq(&claims.sub))
            .filter(platform_user::Column::Enabled.eq(true))
            .one(&state.public_db)
            .await?
            .ok_or(AppError::Unauthorized)?;
        let (roles, menus, permissions) =
            service::access_for_platform_user(&state.public_db, user.id).await?;
        let access = organization::access_for_user(state, &user).await?;
        let context = Arc::new(Self {
            auth: PlatformAuthUser {
                username: claims.sub,
                role: user.role.clone(),
            },
            user,
            roles,
            menus,
            permissions,
            access,
        });
        parts.extensions.insert(context.clone());
        Ok(context)
    }

    pub fn has_permission(&self, code: &str) -> bool {
        self.auth.role == "super_admin"
            || self.permissions.iter().any(|permission| permission == code)
    }
}

impl FromRequestParts<AppState> for PlatformRequestContext {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(PlatformRequestContext::load(parts, state)
            .await?
            .as_ref()
            .clone())
    }
}

impl OptionalFromRequestParts<AppState> for PlatformRequestContext {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Option<Self>, Self::Rejection> {
        if parts.headers.get(header::AUTHORIZATION).is_none() {
            return Ok(None);
        }
        Ok(Some(
            PlatformRequestContext::load(parts, state)
                .await?
                .as_ref()
                .clone(),
        ))
    }
}

#[cfg(test)]
pub(crate) fn test_context(permission: &str, role: &str) -> PlatformRequestContext {
    let now = chrono::Utc::now().naive_utc();
    PlatformRequestContext {
        auth: PlatformAuthUser {
            username: "tester".into(),
            role: role.into(),
        },
        user: platform_user::Model {
            id: 1,
            email: None,
            username: "tester".into(),
            phone: None,
            miniapp_openid: None,
            work_number: None,
            failed_attempts: 0,
            locked_until: None,
            password_hash: String::new(),
            name: None,
            avatar: None,
            org_id: None,
            role: role.into(),
            enabled: true,
            created_at: now,
            updated_at: now,
        },
        roles: Vec::new(),
        menus: Vec::new(),
        permissions: vec![permission.into()],
        access: DataAccess::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_matching_is_exact() {
        assert!(test_context("user:read", "admin").has_permission("user:read"));
        assert!(!test_context("user:read:extra", "admin").has_permission("user:read"));
    }

    #[test]
    fn super_admin_bypasses_button_permissions() {
        assert!(test_context("", "super_admin").has_permission("user:read"));
    }
}
