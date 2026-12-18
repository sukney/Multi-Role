//! 平台基础模块（用户 / 角色 / 部门 / 菜单）的导入导出入口。
//!
//! 全部逻辑在 `shared/grid`，这里只做「路由 + 权限 + 实体」三件事；
//! 新增一张表 = 复制三行 handler（导出 / 模板 / 导入），公共层不用改。

use crate::platform::context::PlatformRequestContext;
use crate::platform::modules::base::authorization::models::menu;
use crate::platform::modules::base::authorization::models::role;
use crate::platform::modules::base::identity::models::platform_user;
use crate::platform::modules::base::organization::models::org;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::grid::{ExportQuery, GridEntity, ImportQuery, ImportReport};
use crate::shared::query::DynamicFilterColumn;
use crate::shared::response::{ApiResponse, AppQuery};
use crate::shared::table_meta::TableMeta;
use axum::extract::{Multipart, State};
use axum::response::Response;
use sea_orm::{ColumnTrait, Iterable, RelationTrait};

// ------------------------------------------------------------------ 用户

#[axboot_api_macro::api_route(get, path = "/platform/users/export", permission = "user:read", summary = "导出用户 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_users(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<platform_user::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/users/import-template", permission = "user:read", summary = "下载用户导入模板",
    responses((status = 200, description = "xlsx 模板")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn user_import_template(
    State(state): State<AppState>,
    context: PlatformRequestContext,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::template_xlsx::<platform_user::Entity>(&state, None).await
}

#[axboot_api_macro::api_route(post, path = "/platform/users/import", permission = "user:manage", summary = "导入用户",
    params(("dryRun" = Option<bool>, Query, description = "只校验不写库")),
    responses((status = 200, description = "导入报告", body = ImportReport)), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn import_users(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ImportQuery>,
    multipart: Multipart,
) -> AppResult<ApiResponse<ImportReport>> {
    let _ = context;
    Ok(ApiResponse::ok(
        crate::shared::grid::import_rows::<platform_user::Entity>(&state, None, None, &query, multipart)
            .await?,
    ))
}

// ------------------------------------------------------------------ 角色

#[axboot_api_macro::api_route(get, path = "/platform/roles/export", permission = "role:read", summary = "导出角色 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_roles(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<role::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/roles/import-template", permission = "role:read", summary = "下载角色导入模板",
    responses((status = 200, description = "xlsx 模板")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn role_import_template(
    State(state): State<AppState>,
    context: PlatformRequestContext,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::template_xlsx::<role::Entity>(&state, None).await
}

#[axboot_api_macro::api_route(post, path = "/platform/roles/import", permission = "role:manage", summary = "导入角色",
    params(("dryRun" = Option<bool>, Query, description = "只校验不写库")),
    responses((status = 200, description = "导入报告", body = ImportReport)), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn import_roles(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ImportQuery>,
    multipart: Multipart,
) -> AppResult<ApiResponse<ImportReport>> {
    let _ = context;
    Ok(ApiResponse::ok(
        crate::shared::grid::import_rows::<role::Entity>(&state, None, None, &query, multipart).await?,
    ))
}

// ------------------------------------------------------------------ 部门

#[axboot_api_macro::api_route(get, path = "/platform/orgs/export", permission = "org:read", summary = "导出部门 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_orgs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<org::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/orgs/import-template", permission = "org:read", summary = "下载部门导入模板",
    responses((status = 200, description = "xlsx 模板")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn org_import_template(
    State(state): State<AppState>,
    context: PlatformRequestContext,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::template_xlsx::<org::Entity>(&state, None).await
}

#[axboot_api_macro::api_route(post, path = "/platform/orgs/import", permission = "org:manage", summary = "导入部门",
    params(("dryRun" = Option<bool>, Query, description = "只校验不写库")),
    responses((status = 200, description = "导入报告", body = ImportReport)), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn import_orgs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ImportQuery>,
    multipart: Multipart,
) -> AppResult<ApiResponse<ImportReport>> {
    let _ = context;
    Ok(ApiResponse::ok(
        crate::shared::grid::import_rows::<org::Entity>(&state, None, None, &query, multipart).await?,
    ))
}

// ------------------------------------------------------------------ 菜单

#[axboot_api_macro::api_route(get, path = "/platform/menus/export", permission = "menu:read", summary = "导出菜单 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn export_menus(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::export_csv::<menu::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/menus/import-template", permission = "menu:read", summary = "下载菜单导入模板",
    responses((status = 200, description = "xlsx 模板")), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn menu_import_template(
    State(state): State<AppState>,
    context: PlatformRequestContext,
) -> AppResult<Response> {
    let _ = context;
    crate::shared::grid::template_xlsx::<menu::Entity>(&state, None).await
}

#[axboot_api_macro::api_route(post, path = "/platform/menus/import", permission = "menu:manage", summary = "导入菜单",
    params(("dryRun" = Option<bool>, Query, description = "只校验不写库")),
    responses((status = 200, description = "导入报告", body = ImportReport)), security(("auth_jwt" = [])), tag = "platform-grid")]
pub async fn import_menus(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<ImportQuery>,
    multipart: Multipart,
) -> AppResult<ApiResponse<ImportReport>> {
    let _ = context;
    Ok(ApiResponse::ok(
        crate::shared::grid::import_rows::<menu::Entity>(&state, None, None, &query, multipart).await?,
    ))
}

/// 编译期断言：四个实体都满足公共层泛型约束。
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
    assert_bounds::<platform_user::Entity>();
    assert_bounds::<role::Entity>();
    assert_bounds::<org::Entity>();
    assert_bounds::<menu::Entity>();
};
