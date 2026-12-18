//! 平台缓存测试接口：验证缓存命中、TTL、失效和跨实例计数。

use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::response::{ApiResponse, AppJson, AppQuery, ValidateRequest};
use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::time::{Duration, Instant};
use utoipa::{IntoParams, ToSchema};

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheStatusView {
    pub available: bool,
    /// 当前缓存后端：memory / redis / disabled。
    pub backend: String,
    pub key_prefix: String,
    pub default_ttl_seconds: u64,
    pub message: String,
}

#[derive(Debug, Deserialize, IntoParams, ToSchema)]
pub struct CacheDemoQuery {
    #[param(min_length = 1, max_length = 64)]
    pub key: String,
}

impl ValidateRequest for CacheDemoQuery {
    fn validate_request(&self) -> AppResult<()> {
        validate_demo_key(&self.key)?;
        Ok(())
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CacheWriteRequest {
    #[schema(min_length = 1, max_length = 64)]
    pub key: String,
    #[schema(value_type = Object)]
    pub value: Value,
    pub ttl_seconds: Option<u64>,
}

impl ValidateRequest for CacheWriteRequest {
    fn validate_request(&self) -> AppResult<()> {
        validate_demo_key(&self.key)?;
        if self
            .ttl_seconds
            .is_some_and(|ttl| !(1..=86_400).contains(&ttl))
        {
            return Err(AppError::Validation(
                "TTL 必须在 1 到 86400 秒之间".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheDemoView {
    pub available: bool,
    pub source: String,
    pub key: String,
    pub ttl_seconds: Option<i64>,
    pub elapsed_ms: u64,
    pub value: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheOperationView {
    pub available: bool,
    pub success: bool,
    pub key: String,
    pub message: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheCounterView {
    pub available: bool,
    pub key: String,
    pub value: Option<i64>,
}

#[axboot_api_macro::api_route(get, path = "/platform/cache/status", permission = "cache:read", summary = "缓存状态",
    responses((status = 200, body = CacheStatusView)), security(("auth_jwt" = [])), tag = "platform-cache")]
pub async fn status(State(state): State<AppState>) -> AppResult<ApiResponse<CacheStatusView>> {
    let available = state.cache.health_check().await;
    let backend = state.cache.backend_name().to_string();
    let message = if backend == "disabled" {
        "缓存已关闭（CACHE_BACKEND=disabled），业务直接访问数据库".to_string()
    } else if available {
        format!("{backend} 缓存可用")
    } else {
        format!("{backend} 缓存不可用，业务已降级到数据库")
    };
    Ok(ApiResponse::ok(CacheStatusView {
        available,
        backend,
        key_prefix: state.cache.prefix().to_string(),
        default_ttl_seconds: state.cache.default_ttl_seconds(),
        message,
    }))
}

#[axboot_api_macro::api_route(get, path = "/platform/cache/demo", permission = "cache:read", summary = "缓存读取效果测试",
    params(CacheDemoQuery), responses((status = 200, body = CacheDemoView)),
    security(("auth_jwt" = [])), tag = "platform-cache")]
pub async fn read_demo(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<CacheDemoQuery>,
) -> AppResult<ApiResponse<CacheDemoView>> {
    let started = Instant::now();
    let key = validate_demo_key(&query.key)?;
    let cache_key = format!("demo:{key}");
    let available = state.cache.health_check().await;

    let (source, value, ttl_seconds) = if !available {
        let value = load_demo_value(&state.sqlx_pool).await?;
        ("degraded".to_string(), Some(value), None)
    } else if let Some(value) = state.cache.get_json::<Value>(&cache_key).await {
        let ttl = state.cache.ttl(&cache_key).await;
        ("hit".to_string(), Some(value), ttl)
    } else {
        let value = load_demo_value(&state.sqlx_pool).await?;
        let stored = state
            .cache
            .set_json(&cache_key, &value, Some(Duration::from_secs(30)))
            .await;
        let ttl = if stored {
            state.cache.ttl(&cache_key).await
        } else {
            None
        };
        (
            if stored {
                "miss".to_string()
            } else {
                "degraded".to_string()
            },
            Some(value),
            ttl,
        )
    };

    Ok(ApiResponse::ok(CacheDemoView {
        available,
        source,
        key,
        ttl_seconds,
        elapsed_ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        value: value.map(|value| value.to_string()),
    }))
}

#[axboot_api_macro::api_route(post, path = "/platform/cache/demo", permission = "cache:manage", summary = "写入缓存测试数据",
    request_body = CacheWriteRequest, responses((status = 200, body = CacheOperationView)),
    security(("auth_jwt" = [])), tag = "platform-cache")]
pub async fn write_demo(
    State(state): State<AppState>,
    AppJson(request): AppJson<CacheWriteRequest>,
) -> AppResult<ApiResponse<CacheOperationView>> {
    let key = validate_demo_key(&request.key)?;
    let cache_key = format!("demo:{key}");
    let available = state.cache.health_check().await;
    let success = state
        .cache
        .set_json(
            &cache_key,
            &request.value,
            request.ttl_seconds.map(Duration::from_secs),
        )
        .await;
    Ok(ApiResponse::ok(CacheOperationView {
        available,
        success,
        key,
        message: if success {
            "缓存写入成功".to_string()
        } else {
            "缓存写入失败，当前缓存后端不可用".to_string()
        },
    }))
}

#[axboot_api_macro::api_route(delete, path = "/platform/cache/demo/{key}", permission = "cache:manage", summary = "删除缓存测试数据",
    params(("key" = String, Path, description = "缓存测试键")), responses((status = 200, body = CacheOperationView)),
    security(("auth_jwt" = [])), tag = "platform-cache")]
pub async fn delete_demo(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> AppResult<ApiResponse<CacheOperationView>> {
    let key = validate_demo_key(&key)?;
    let available = state.cache.health_check().await;
    let success = state.cache.delete(&format!("demo:{key}")).await;
    Ok(ApiResponse::ok(CacheOperationView {
        available,
        success,
        key,
        message: if success {
            "缓存删除成功".to_string()
        } else {
            "缓存删除失败，当前缓存后端不可用".to_string()
        },
    }))
}

#[axboot_api_macro::api_route(post, path = "/platform/cache/counter/{key}", permission = "cache:manage", summary = "分布式缓存计数器",
    params(("key" = String, Path, description = "计数器键")), responses((status = 200, body = CacheCounterView)),
    security(("auth_jwt" = [])), tag = "platform-cache")]
pub async fn increment_counter(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> AppResult<ApiResponse<CacheCounterView>> {
    let key = validate_demo_key(&key)?;
    let available = state.cache.health_check().await;
    let value = state.cache.increment(&format!("counter:{key}")).await;
    Ok(ApiResponse::ok(CacheCounterView {
        available: available && value.is_some(),
        key,
        value,
    }))
}

async fn load_demo_value(pool: &PgPool) -> AppResult<Value> {
    let (cached_at, database) =
        sqlx::query_as::<_, (String, String)>("SELECT now()::text, current_database()")
            .fetch_one(pool)
            .await?;
    Ok(serde_json::json!({
        "cached_at": cached_at,
        "database": database,
    }))
}

fn validate_demo_key(key: &str) -> AppResult<String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 64 {
        return Err(AppError::Validation(
            "缓存键长度必须在 1 到 64 个字符之间".to_string(),
        ));
    }
    if !key
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(AppError::Validation(
            "缓存键只能包含字母、数字、下划线、连字符和小数点".to_string(),
        ));
    }
    Ok(key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_demo_keys() {
        assert_eq!(validate_demo_key(" demo-1.0 ").unwrap(), "demo-1.0");
        assert!(validate_demo_key("").is_err());
        assert!(validate_demo_key("bad key").is_err());
        assert!(validate_demo_key(&"a".repeat(65)).is_err());
    }

    #[test]
    fn validates_cache_write_ttl() {
        let mut request = CacheWriteRequest {
            key: "demo".to_string(),
            value: Value::Null,
            ttl_seconds: Some(0),
        };
        assert!(request.validate_request().is_err());
        request.ttl_seconds = Some(86_401);
        assert!(request.validate_request().is_err());
        request.ttl_seconds = Some(60);
        assert!(request.validate_request().is_ok());
    }
}
