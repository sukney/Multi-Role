use crate::platform::context::PlatformRequestContext;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{ApiResponse, AppJson, AppQuery};
use crate::shared::storage::service;
use crate::shared::storage::service::{
    CompleteUploadRequest, CreateUploadRequest, CreateUploadResponse, DownloadQuery, FileListQuery,
    FileView, RenameFileRequest, SignPartsRequest, SignPartsResponse, StorageTestResult,
    UploadSessionView,
};
use crate::shared::storage::signing::SignedUpload;
use axum::extract::{Path, State};

#[axboot_api_macro::api_route(get, path = "/platform/storage/test", permission = "platform_settings:edit", summary = "测试对象存储连接",
    responses((status = 200, body = StorageTestResult)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn test_storage(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
) -> AppResult<ApiResponse<StorageTestResult>> {
    Ok(ApiResponse::ok(service::test_storage(&state).await?))
}

#[axboot_api_macro::api_route(post, path = "/platform/files/uploads", permission = "file:upload", summary = "创建文件上传会话", request_body = CreateUploadRequest,
    responses((status = 200, body = CreateUploadResponse)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn create_upload(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppJson(request): AppJson<CreateUploadRequest>,
) -> AppResult<ApiResponse<CreateUploadResponse>> {
    Ok(ApiResponse::ok(
        service::create_upload(&state, context.user.id, request).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/files/{id}/parts:sign", permission = "file:upload", summary = "签发分片上传地址", params(("id" = i64, Path)), request_body = SignPartsRequest,
    responses((status = 200, body = SignPartsResponse)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn sign_parts(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(request): AppJson<SignPartsRequest>,
) -> AppResult<ApiResponse<SignPartsResponse>> {
    Ok(ApiResponse::ok(
        service::sign_parts(&state, context.user.id, id, request).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/files/{id}/parts", permission = "file:upload", summary = "查询已上传分片", params(("id" = i64, Path)),
    responses((status = 200, body = UploadSessionView)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn list_parts(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<UploadSessionView>> {
    Ok(ApiResponse::ok(
        service::list_parts(&state, context.user.id, id).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/files/{id}/complete", permission = "file:upload", summary = "完成文件上传", params(("id" = i64, Path)), request_body = CompleteUploadRequest,
    responses((status = 200, body = FileView)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn complete_upload(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(request): AppJson<CompleteUploadRequest>,
) -> AppResult<ApiResponse<FileView>> {
    Ok(ApiResponse::ok(
        service::complete_upload(&state, context.user.id, id, request).await?,
    ))
}

#[axboot_api_macro::api_route(delete, path = "/platform/files/{id}/upload", permission = "file:upload", summary = "取消文件上传", params(("id" = i64, Path)),
    responses((status = 200)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn cancel_upload(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    service::cancel_upload(&state, context.user.id, id).await?;
    Ok(ApiResponse::empty())
}

#[axboot_api_macro::api_route(get, path = "/platform/files", permission = "file:read", summary = "平台文件列表", params(FileListQuery, PageQuery),
    responses((status = 200, body = Page<FileView>)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn list_files(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    AppQuery(query): AppQuery<FileListQuery>,
) -> AppResult<ApiResponse<Page<FileView>>> {
    let page = query.pagination();
    Ok(ApiResponse::ok(service::list(&state, &query, &page).await?))
}

#[axboot_api_macro::api_route(get, path = "/platform/files/{id}", permission = "file:read", summary = "平台文件详情", params(("id" = i64, Path)),
    responses((status = 200, body = FileView)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn get_file(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<FileView>> {
    let (file, _) = service::download(&state, id, false).await?;
    Ok(ApiResponse::ok(file))
}

#[axboot_api_macro::api_route(get, path = "/platform/files/{id}/download", permission = "file:read", summary = "获取文件临时访问地址", params(("id" = i64, Path)),
    responses((status = 200, body = SignedUpload)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn download(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppQuery(query): AppQuery<DownloadQuery>,
) -> AppResult<ApiResponse<SignedUpload>> {
    let (_, upload) = service::download(&state, id, query.inline).await?;
    Ok(ApiResponse::ok(upload))
}

#[axboot_api_macro::api_route(put, path = "/platform/files/{id}/name", permission = "file:upload", summary = "重命名文件", params(("id" = i64, Path)), request_body = RenameFileRequest,
    responses((status = 200, body = FileView)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn rename(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(request): AppJson<RenameFileRequest>,
) -> AppResult<ApiResponse<FileView>> {
    Ok(ApiResponse::ok(service::rename(&state, id, request).await?))
}

#[axboot_api_macro::api_route(delete, path = "/platform/files/{id}", permission = "file:delete", summary = "删除文件", params(("id" = i64, Path)),
    responses((status = 200)), security(("auth_jwt" = [])), tag = "platform-files")]
pub async fn delete(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    service::delete(&state, id).await?;
    Ok(ApiResponse::empty())
}
