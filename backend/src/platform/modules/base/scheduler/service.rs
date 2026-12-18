//! 平台定时任务业务编排。

use super::models::{LogQuery, LogResponse, TaskResponse, UpdateCronRequest};
use super::repository;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{OperationAudit, ValidateRequest};

pub async fn list_tasks(state: &AppState, q: &PageQuery) -> AppResult<Page<TaskResponse>> {
    repository::list_tasks(&state.public_db, q).await
}

pub async fn update_task(
    state: &AppState,
    id: i64,
    request: UpdateCronRequest,
) -> AppResult<(TaskResponse, OperationAudit)> {
    request.validate_request()?;
    let cron = request.cron.trim().to_string();
    crate::shared::scheduler::validate_cron(&cron)?;
    repository::update_cron(state, id, cron).await
}

pub async fn list_task_logs(
    state: &AppState,
    id: i64,
    query: &LogQuery,
) -> AppResult<Page<LogResponse>> {
    repository::list_task_logs(&state.public_db, id, query).await
}
