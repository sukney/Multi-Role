//! 平台响应翻译 API 门面，业务实现保留在 shared::translation。

use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{ApiResponse, AppJson, AppQuery, ValidateRequest};
use crate::shared::translation::{
    self, CreateTranslationRequest, TranslationBatchResult, TranslationOverview, TranslationQuery,
    TranslationView, UpdateTranslationRequest,
};
use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/translations", permission = "translation:read", summary = "翻译项列表",
    responses((status = 200, description = "翻译项分页列表", body = Page<TranslationView>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn list_translations(
    State(state): State<AppState>,
    AppQuery(page): AppQuery<PageQuery>,
    AppQuery(query): AppQuery<TranslationQuery>,
) -> AppResult<ApiResponse<Page<TranslationView>>> {
    Ok(ApiResponse::ok(
        translation::list_translations(&state.sqlx_pool, &page, &query).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/translations/overview", permission = "translation:read", summary = "翻译服务状态",
    responses((status = 200, description = "翻译数量、缓存与 AI 接口状态", body = TranslationOverview),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn get_overview(
    State(state): State<AppState>,
) -> AppResult<ApiResponse<TranslationOverview>> {
    Ok(ApiResponse::ok(
        translation::translation_overview(
            &state.sqlx_pool,
            &state.translation_cache,
            &state.config.i18n,
        )
        .await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/translations", permission = "translation:manage", summary = "新增翻译项",
    request_body = CreateTranslationRequest, responses((status = 200, description = "翻译项已创建", body = TranslationView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn create_translation(
    State(state): State<AppState>,
    AppJson(request): AppJson<CreateTranslationRequest>,
) -> AppResult<ApiResponse<TranslationView>> {
    Ok(ApiResponse::ok(
        translation::create_translation(&state.sqlx_pool, &state.translation_cache, request)
            .await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/translations/{id}", permission = "translation:manage", summary = "修改翻译项",
    params(("id" = i64, Path, description = "翻译项雪花 ID")), request_body = UpdateTranslationRequest,
    responses((status = 200, description = "翻译项已更新", body = TranslationView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn update_translation(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppJson(request): AppJson<UpdateTranslationRequest>,
) -> AppResult<ApiResponse<TranslationView>> {
    Ok(ApiResponse::ok(
        translation::update_translation(&state.sqlx_pool, &state.translation_cache, id, request)
            .await?,
    ))
}

#[axboot_api_macro::api_route(delete, path = "/platform/translations/{id}", permission = "translation:manage", summary = "删除翻译项",
    params(("id" = i64, Path, description = "翻译项雪花 ID")), responses((status = 200, description = "删除成功"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn delete_translation(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    translation::delete_translation(&state.sqlx_pool, &state.translation_cache, id).await?;
    Ok(ApiResponse::empty())
}

#[axboot_api_macro::api_route(post, path = "/platform/translations/{id}/translate", permission = "translation:manage", summary = "使用 AI 重新翻译",
    params(("id" = i64, Path, description = "翻译项雪花 ID")),
    responses((status = 200, description = "翻译完成", body = TranslationView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn translate_one(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<TranslationView>> {
    Ok(ApiResponse::ok(
        translation::translate_one(
            &state.sqlx_pool,
            &state.translation_cache,
            &state.config.i18n,
            id,
        )
        .await?,
    ))
}

#[derive(Debug, Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
pub struct BatchTranslationQuery {
    /// 本次处理数量，默认 20，最大 100。
    pub limit: Option<u64>,
}

impl ValidateRequest for BatchTranslationQuery {
    fn validate_request(&self) -> AppResult<()> {
        if self.limit.is_some_and(|limit| limit == 0 || limit > 100) {
            return Err(crate::shared::errors::AppError::Validation(
                "翻译数量必须在 1 到 100 之间".to_string(),
            ));
        }
        Ok(())
    }
}

#[axboot_api_macro::api_route(post, path = "/platform/translations/translate-pending", permission = "translation:manage", summary = "批量翻译待处理项",
    params(BatchTranslationQuery), responses((status = 200, description = "批量翻译结果", body = TranslationBatchResult),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn translate_pending(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<BatchTranslationQuery>,
) -> AppResult<ApiResponse<TranslationBatchResult>> {
    Ok(ApiResponse::ok(
        translation::translate_pending(
            &state.sqlx_pool,
            &state.translation_cache,
            &state.config.i18n,
            query.limit.unwrap_or(20),
        )
        .await?,
    ))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheRefreshResult {
    pub cached: u64,
}

#[axboot_api_macro::api_route(post, path = "/platform/translations/refresh-cache", permission = "translation:manage", summary = "重新加载翻译缓存",
    responses((status = 200, description = "缓存已刷新", body = CacheRefreshResult),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-translations")]
pub async fn refresh_cache(
    State(state): State<AppState>,
) -> AppResult<ApiResponse<CacheRefreshResult>> {
    let cached = translation::reload_cache(&state.sqlx_pool, &state.translation_cache).await?;
    Ok(ApiResponse::ok(CacheRefreshResult { cached }))
}
