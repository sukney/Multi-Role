//! 平台审计日志查询。

use super::models::{
    platform_error_log, platform_login_log, platform_operation_log, ErrorLogResponse,
    LoginLogResponse, OperationLogResponse,
};
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{
    apply_default_order, filters_reference_field, log_window_start, Page, PageQuery,
};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};

pub async fn list_login_logs(
    db: &DatabaseConnection,
    q: &PageQuery,
) -> AppResult<Page<LoginLogResponse>> {
    use platform_login_log::{Column, Entity};
    let mut query = Entity::find();
    if !filters_reference_field(q, "created_at") {
        query = query.filter(Column::CreatedAt.gte(log_window_start()));
    }
    let query = apply_default_order(query, q, |query| query.order_by_desc(Column::CreatedAt));
    let (items, total) =
        crate::shared::query::paginate_select::<Entity, Column>(query, q, db).await?;
    Ok(Page::new(
        items.into_iter().map(LoginLogResponse::from).collect(),
        total,
    ))
}

pub async fn list_operation_logs(
    state: &AppState,
    q: &PageQuery,
) -> AppResult<Page<OperationLogResponse>> {
    use platform_operation_log::{Column, Entity};
    let mut query = Entity::find();
    if !filters_reference_field(q, "created_at") {
        query = query.filter(Column::CreatedAt.gte(log_window_start()));
    }
    let query = apply_default_order(query, q, |query| query.order_by_desc(Column::CreatedAt));
    let (items, total) =
        crate::shared::query::paginate_select::<Entity, Column>(query, q, &state.public_db).await?;
    let items = items
        .into_iter()
        .map(OperationLogResponse::from)
        .collect::<Vec<_>>();
    Ok(Page::new(items, total))
}

pub async fn list_error_logs(
    db: &DatabaseConnection,
    q: &PageQuery,
) -> AppResult<Page<ErrorLogResponse>> {
    use platform_error_log::{Column, Entity};
    let mut query = Entity::find();
    if !filters_reference_field(q, "created_at") {
        query = query.filter(Column::CreatedAt.gte(log_window_start()));
    }
    let query = apply_default_order(query, q, |query| query.order_by_desc(Column::CreatedAt));
    let (items, total) =
        crate::shared::query::paginate_select::<Entity, Column>(query, q, db).await?;
    Ok(Page::new(
        items.into_iter().map(ErrorLogResponse::from).collect(),
        total,
    ))
}
