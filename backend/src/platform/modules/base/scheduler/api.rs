//! 平台定时任务 HTTP API。

use super::models::{LogQuery, LogResponse, TaskResponse, UpdateCronRequest};
use super::service;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{ApiResponse, AppJson, AppQuery, AuditedResponse};
use axum::extract::{Path, State};

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/scheduled-tasks", permission = "scheduler:read", summary = "定时任务列表",
    responses((status = 200, description = "任务分页结果", body = Page<TaskResponse>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-scheduled-tasks")]
pub async fn list_scheduled_tasks(
    State(state): State<AppState>,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<TaskResponse>>> {
    Ok(ApiResponse::ok(service::list_tasks(&state, &q).await?))
}

#[axboot_api_macro::api_route(put, path = "/platform/scheduled-tasks/{id}", permission = "scheduler:manage", summary = "修改定时任务 cron",
    params(("id" = i64, Path, description = "任务雪花 ID")), request_body = UpdateCronRequest,
    responses((status = 200, description = "任务已更新", body = TaskResponse),
        (status = 400, description = "非法 cron 表达式"), (status = 404, description = "任务不存在"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-scheduled-tasks")]
pub async fn update_scheduled_task(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppJson(payload): AppJson<UpdateCronRequest>,
) -> AppResult<AuditedResponse<TaskResponse>> {
    let (task, audit) = service::update_task(&state, id, payload).await?;
    Ok(AuditedResponse(ApiResponse::ok(task), audit))
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/scheduled-tasks/{id}/logs", permission = "scheduler:read", summary = "定时任务执行日志",
    params(("id" = i64, Path, description = "任务雪花 ID")),
    responses((status = 200, description = "执行日志分页结果", body = Page<LogResponse>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-scheduled-tasks")]
pub async fn list_scheduled_task_logs(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppQuery(query): AppQuery<LogQuery>,
) -> AppResult<ApiResponse<Page<LogResponse>>> {
    Ok(ApiResponse::ok(
        service::list_task_logs(&state, id, &query).await?,
    ))
}
