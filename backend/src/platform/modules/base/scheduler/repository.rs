//! 平台定时任务与执行日志持久化。

use super::models::{scheduled_task, scheduled_task_log, LogQuery, LogResponse, TaskResponse};
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::query::{apply_default_order, Page, PageQuery};
use crate::shared::response::OperationAudit;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder,
    QuerySelect, Set, TransactionTrait,
};

// 提交失败后的反向重排必须在下一次 cron 更新之前完成。
static CRON_UPDATE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn list_tasks(db: &DatabaseConnection, q: &PageQuery) -> AppResult<Page<TaskResponse>> {
    use scheduled_task::{Column, Entity};
    let query = apply_default_order(Entity::find(), q, |query| query.order_by_asc(Column::Id));
    let (tasks, total) =
        crate::shared::query::paginate_select::<Entity, Column>(query, q, db).await?;
    Ok(Page::new(
        tasks.into_iter().map(TaskResponse::from).collect(),
        total,
    ))
}

pub async fn update_cron(
    state: &AppState,
    id: i64,
    cron: String,
) -> AppResult<(TaskResponse, OperationAudit)> {
    use scheduled_task::{ActiveModel, Entity};
    let _update_guard = CRON_UPDATE_LOCK.lock().await;
    let txn = state.public_db.begin().await?;
    let existing = Entity::find_by_id(id)
        .lock(sea_orm::sea_query::LockType::Update)
        .one(&txn)
        .await?
        .ok_or_else(|| AppError::NotFound("Scheduled task not found".into()))?;
    let mut active: ActiveModel = existing.clone().into();
    active.cron = Set(cron);
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    crate::shared::scheduler::validate_cron(active.cron.as_ref())?;
    let updated = active.update(&txn).await?;
    crate::shared::scheduler::reschedule(state, &updated).await?;
    if let Err(error) = txn.commit().await {
        if let Err(restore_error) = crate::shared::scheduler::reschedule(state, &existing).await {
            tracing::error!(
                task_id = id,
                "scheduler rollback compensation failed: {restore_error}"
            );
        }
        return Err(error.into());
    }
    let audit = OperationAudit::between(&existing, &updated);
    Ok((TaskResponse::from(updated), audit))
}

pub async fn list_task_logs(
    db: &DatabaseConnection,
    id: i64,
    query: &LogQuery,
) -> AppResult<Page<LogResponse>> {
    use scheduled_task_log::{Column, Entity};
    let page = query.to_page_query();
    let mut select = Entity::find().filter(Column::TaskId.eq(id));
    if let Some(from) = super::models::parse_log_date(&query.start_from, false) {
        select = select.filter(Column::StartedAt.gte(from));
    }
    if let Some(to) = super::models::parse_log_date(&query.start_to, true) {
        select = select.filter(Column::StartedAt.lt(to));
    }
    let select = apply_default_order(select, &page, |query| {
        query.order_by_desc(Column::StartedAt)
    });
    let (logs, total) =
        crate::shared::query::paginate_select::<Entity, Column>(select, &page, db).await?;
    Ok(Page::new(
        logs.into_iter().map(LogResponse::from).collect(),
        total,
    ))
}
