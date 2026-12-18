//! 平台审计日志 HTTP API。

use super::models::{ErrorLogResponse, LoginLogResponse, OperationLogResponse};
use super::repository;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{ApiResponse, AppQuery};
use axum::extract::State;

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/logs/login", permission = "audit:read", summary = "平台登录日志列表",
    responses((status = 200, description = "登录日志分页结果", body = Page<LoginLogResponse>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-logs")]
pub async fn list_login_logs(
    State(state): State<AppState>,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<LoginLogResponse>>> {
    Ok(ApiResponse::ok(
        repository::list_login_logs(&state.public_db, &q).await?,
    ))
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/logs/operation", permission = "audit:read", summary = "平台操作日志列表",
    responses((status = 200, description = "操作日志分页结果", body = Page<OperationLogResponse>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-logs")]
pub async fn list_operation_logs(
    State(state): State<AppState>,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<OperationLogResponse>>> {
    Ok(ApiResponse::ok(
        repository::list_operation_logs(&state, &q).await?,
    ))
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/logs/error", permission = "audit:read", summary = "平台系统错误日志列表",
    responses((status = 200, description = "错误日志分页结果", body = Page<ErrorLogResponse>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-logs")]
pub async fn list_error_logs(
    State(state): State<AppState>,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<ErrorLogResponse>>> {
    Ok(ApiResponse::ok(
        repository::list_error_logs(&state.public_db, &q).await?,
    ))
}
