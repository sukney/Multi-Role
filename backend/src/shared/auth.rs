//! 认证模块
//!
//! 平台管理认证（Platform JWT）：
//! - POST /platform/login → PlatformClaims（使用 platform_jwt_secret）
//! - 平台业务接口从 Authorization: Bearer <token> 解析出 PlatformAuthUser

use crate::shared::config::AuthConfig;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

// ============================================================================
// PlatformClaims —— 平台管理 JWT 载荷
// ============================================================================

/// 平台管理 JWT 载荷
#[derive(Debug, Serialize, Deserialize)]
pub struct PlatformClaims {
    /// 用户名（内部身份标识）
    pub sub: String,
    /// 平台角色（如 "admin"、"super_admin"）
    pub role: String,
    /// 过期时间 (unix timestamp)
    pub exp: i64,
}

impl PlatformClaims {
    pub fn new(username: String, role: String, expires_in_seconds: i64) -> Self {
        Self {
            sub: username,
            role,
            exp: (Utc::now() + Duration::seconds(expires_in_seconds)).timestamp(),
        }
    }
}

// ============================================================================
// PlatformAuthUser —— 从平台 JWT 解析出的已认证用户
// ============================================================================

/// 已认证的平台用户（从平台 JWT 中解析）
#[derive(Debug, Clone)]
pub struct PlatformAuthUser {
    pub username: String,
    pub role: String,
}

impl FromRequestParts<AppState> for PlatformAuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let context = crate::platform::context::PlatformRequestContext::load(parts, state).await?;
        Ok(context.auth.clone())
    }
}

// ============================================================================
// 编码 / 解码平台 JWT
// ============================================================================

/// 使用平台密钥编码 JWT
pub fn encode_platform_token(claims: &PlatformClaims, auth: &AuthConfig) -> AppResult<String> {
    encode(
        &Header::default(),
        claims,
        &EncodingKey::from_secret(auth.platform_jwt_secret.as_bytes()),
    )
    .map_err(|e| AppError::internal(format!("JWT encode error: {}", e)))
}

/// 使用平台密钥解码 JWT
pub fn decode_platform_token(token: &str, auth: &AuthConfig) -> AppResult<PlatformClaims> {
    let token_data = decode::<PlatformClaims>(
        token,
        &DecodingKey::from_secret(auth.platform_jwt_secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| AppError::Unauthorized)?;
    Ok(token_data.claims)
}

// ============================================================================
// 登录请求 / 响应
// ============================================================================

#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
/// 登录请求体：账号（用户名/邮箱/手机号任一）+ 明文密码
pub struct LoginRequest {
    /// 账号：用户名 / 邮箱 / 手机号 任一
    #[serde(default)]
    #[schema(required = true, max_length = 255, example = "admin@example.com")]
    pub account: String,
    /// 密码（明文，服务端做哈希比对）
    #[serde(default)]
    #[schema(required = true, max_length = 255, example = "secret123")]
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
/// 登录响应：返回 JWT token
pub struct LoginResponse {
    /// JWT token（后续请求用 Authorization: Bearer {token} 发送）
    pub token: String,
    /// Token 类型，固定为 "Bearer"
    pub token_type: &'static str,
    /// 秒级有效时长
    pub expires_in: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::response::ValidateRequest;
    use serde_json::json;

    fn validation_message(request: &LoginRequest) -> Option<String> {
        match request.validate_request() {
            Err(AppError::Validation(message)) => Some(message),
            _ => None,
        }
    }

    #[test]
    fn missing_login_fields_return_business_validation_errors() {
        let request: LoginRequest =
            serde_json::from_value(json!({ "password": "secret123" })).unwrap();
        assert_eq!(
            validation_message(&request).as_deref(),
            Some("账号不能为空")
        );

        let request: LoginRequest =
            serde_json::from_value(json!({ "account": "admin@example.com" })).unwrap();
        assert_eq!(
            validation_message(&request).as_deref(),
            Some("密码不能为空")
        );
    }

    #[test]
    fn blank_login_account_returns_validation_error() {
        let request: LoginRequest = serde_json::from_value(json!({
            "account": "   ",
            "password": "secret123"
        }))
        .unwrap();
        assert_eq!(
            validation_message(&request).as_deref(),
            Some("账号不能为空")
        );
    }
}
