//! 平台全局系统设置 API 门面，业务实现保留在 shared::settings。

use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::response::{ApiResponse, AppJson};
use crate::shared::settings::{
    get_effective, list_effective, save, SaveSettingRequest, SettingScope, SettingView,
    SettingWriteResult,
};
use axum::extract::{Path, State};

#[axboot_api_macro::api_route(get, path = "/platform/settings", permission = "platform_settings:edit", summary = "全局系统设置列表",
    responses((status = 200, description = "按设置分类返回全局配置", body = [SettingView]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-settings")]
pub async fn list_settings(
    State(state): State<AppState>,
) -> AppResult<ApiResponse<Vec<SettingView>>> {
    Ok(ApiResponse::ok(
        list_effective(&state.public_db, None).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/settings/{category}", permission = "platform_settings:edit", summary = "全局设置详情",
    params(("category" = String, Path, description = "设置分类编码")),
    responses((status = 200, description = "全局设置", body = SettingView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-settings")]
pub async fn get_setting(
    State(state): State<AppState>,
    Path(category): Path<String>,
) -> AppResult<ApiResponse<SettingView>> {
    Ok(ApiResponse::ok(
        get_effective(&state.public_db, &category, None).await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/settings/{category}", permission = "platform_settings:edit", summary = "保存全局设置",
    params(("category" = String, Path, description = "设置分类编码")), request_body = SaveSettingRequest,
    responses((status = 200, description = "设置已保存", body = SettingWriteResult),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-settings")]
pub async fn save_setting(
    State(state): State<AppState>,
    Path(category): Path<String>,
    AppJson(request): AppJson<SaveSettingRequest>,
) -> AppResult<ApiResponse<SettingWriteResult>> {
    let result = save(&state, &category, SettingScope::Global, None, request).await?;
    Ok(ApiResponse::ok(result))
}