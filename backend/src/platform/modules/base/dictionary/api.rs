//! 平台全局数据字典 API 门面，业务实现保留在 shared::dictionary。

use crate::shared::db::AppState;
use crate::shared::dictionary::{
    self, DictionaryItemRequest, DictionaryItemView, DictionaryQuery, DictionaryTypeRequest,
    DictionaryTypeView,
};
use crate::shared::errors::AppResult;
use crate::shared::response::{ApiResponse, AppJson, AppQuery};
use axum::extract::{Path, State};

#[axboot_api_macro::api_route(get, path = "/platform/dictionaries/types", permission = "dictionary:read", summary = "全局字典类型列表",
    params(DictionaryQuery), responses((status = 200, description = "字典类型列表", body = [DictionaryTypeView]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn list_types(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<DictionaryQuery>,
) -> AppResult<ApiResponse<Vec<DictionaryTypeView>>> {
    Ok(ApiResponse::ok(
        dictionary::list_types(&state.sqlx_pool, &state.cache, &query).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/dictionaries/types", permission = "dictionary:manage", summary = "新增全局字典类型",
    request_body = DictionaryTypeRequest, responses((status = 200, description = "字典类型已创建", body = DictionaryTypeView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn create_type(
    State(state): State<AppState>,
    AppJson(request): AppJson<DictionaryTypeRequest>,
) -> AppResult<ApiResponse<DictionaryTypeView>> {
    Ok(ApiResponse::ok(
        dictionary::create_type(&state, request).await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/dictionaries/types/{id}", permission = "dictionary:manage", summary = "修改全局字典类型",
    params(("id" = i64, Path, description = "字典类型雪花 ID")), request_body = DictionaryTypeRequest,
    responses((status = 200, description = "字典类型已更新", body = DictionaryTypeView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn update_type(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppJson(request): AppJson<DictionaryTypeRequest>,
) -> AppResult<ApiResponse<DictionaryTypeView>> {
    Ok(ApiResponse::ok(
        dictionary::update_type(&state, id, request).await?,
    ))
}

#[axboot_api_macro::api_route(delete, path = "/platform/dictionaries/types/{id}", permission = "dictionary:manage", summary = "删除全局字典类型及其字典项",
    params(("id" = i64, Path, description = "字典类型雪花 ID")), responses((status = 200, description = "删除成功"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn delete_type(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    dictionary::delete_type(&state, id).await?;
    Ok(ApiResponse::empty())
}

#[axboot_api_macro::api_route(get, path = "/platform/dictionaries/items", permission = "dictionary:read", summary = "全局字典项列表",
    params(DictionaryQuery), responses((status = 200, description = "字典项列表", body = [DictionaryItemView]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn list_items(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<DictionaryQuery>,
) -> AppResult<ApiResponse<Vec<DictionaryItemView>>> {
    Ok(ApiResponse::ok(
        dictionary::list_items(&state.sqlx_pool, &state.cache, &query, false).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/dictionaries/items", permission = "dictionary:manage", summary = "新增全局字典项",
    request_body = DictionaryItemRequest, responses((status = 200, description = "字典项已创建", body = DictionaryItemView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn create_item(
    State(state): State<AppState>,
    AppJson(request): AppJson<DictionaryItemRequest>,
) -> AppResult<ApiResponse<DictionaryItemView>> {
    Ok(ApiResponse::ok(
        dictionary::create_item(&state, request).await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/dictionaries/items/{id}", permission = "dictionary:manage", summary = "修改全局字典项",
    params(("id" = i64, Path, description = "字典项雪花 ID")), request_body = DictionaryItemRequest,
    responses((status = 200, description = "字典项已更新", body = DictionaryItemView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn update_item(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppJson(request): AppJson<DictionaryItemRequest>,
) -> AppResult<ApiResponse<DictionaryItemView>> {
    Ok(ApiResponse::ok(
        dictionary::update_item(&state, id, request).await?,
    ))
}

#[axboot_api_macro::api_route(delete, path = "/platform/dictionaries/items/{id}", permission = "dictionary:manage", summary = "删除全局字典项",
    params(("id" = i64, Path, description = "字典项雪花 ID")), responses((status = 200, description = "删除成功"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-dictionaries")]
pub async fn delete_item(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    dictionary::delete_item(&state, id).await?;
    Ok(ApiResponse::empty())
}
