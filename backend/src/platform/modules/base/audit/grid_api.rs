//! 日志审计三张表的导出入口（只导出，不回灌导入）。
//!
//! 与 `platform/grid_api.rs` 同构：路由 + 权限 + 实体，其余全在 `shared::grid`。

use crate::platform::context::PlatformRequestContext;
use crate::platform::modules::base::audit::models::platform_error_log;
use crate::platform::modules::base::audit::models::platform_login_log;
use crate::platform::modules::base::audit::models::platform_operation_log;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::grid::{ExportQuery, GridEntity};
use crate::shared::query::DynamicFilterColumn;
use crate::shared::response::AppQuery;
use crate::shared::table_meta::TableMeta;
use axum::extract::State;
use axum::response::Response;
use sea_orm::{ColumnTrait, Iterable, RelationTrait};

#[axboot_api_macro::api_route(get, path = "/platform/logs/login/export", permission = "audit:read", summary = "导出登录日志 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_login_logs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<platform_login_log::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/logs/operation/export", permission = "audit:read", summary = "导出操作日志 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_operation_logs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<platform_operation_log::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/logs/error/export", permission = "audit:read", summary = "导出系统错误日志 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_error_logs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<platform_error_log::Entity>(&state, None, None, None, &query).await
}

/// 编译期断言：三张日志表都满足公共层泛型约束。
const _: fn() = || {
    fn assert_bounds<E>()
    where
        E: GridEntity,
        E::Model: TableMeta,
        E::Column: DynamicFilterColumn + Copy + ColumnTrait,
        E::Model: Send + Sync,
        E::Relation: RelationTrait + Iterable,
    {
    }
    assert_bounds::<platform_login_log::Entity>();
    assert_bounds::<platform_operation_log::Entity>();
    assert_bounds::<platform_error_log::Entity>();
};
