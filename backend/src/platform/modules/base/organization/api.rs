//! 平台组织 HTTP API。

use super::service::{self, OrgRequest, OrgView};
use crate::platform::context::PlatformRequestContext;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::PageQuery;
use crate::shared::response::{ApiResponse, AppJson, AppQuery, AuditedResponse};
use axum::extract::{Path, State};

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/orgs", permission = "org:read", summary = "部门列表", responses((status = 200, description = "可见部门完整列表", body = [OrgView])), security(("auth_jwt" = [])), tag = "platform-orgs")]
pub async fn list_orgs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Vec<OrgView>>> {
    Ok(ApiResponse::ok(
        service::list_orgs(&state.public_db, &context.access, &q).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/orgs/assignable", permission = "user:read", summary = "用户可分配部门列表", responses((status = 200, description = "当前部门及下级部门完整列表", body = [OrgView])), security(("auth_jwt" = [])), tag = "platform-orgs")]
pub async fn list_assignable_orgs(
    State(state): State<AppState>,
    context: PlatformRequestContext,
) -> AppResult<ApiResponse<Vec<OrgView>>> {
    Ok(ApiResponse::ok(
        service::list_assignable_orgs(&state, context.user.org_id, &context.access).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/orgs", permission = "org:manage", summary = "新增部门", request_body = OrgRequest, responses((status = 200, description = "部门已创建", body = OrgView)), security(("auth_jwt" = [])), tag = "platform-orgs")]
pub async fn create_org(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppJson(req): AppJson<OrgRequest>,
) -> AppResult<ApiResponse<OrgView>> {
    Ok(ApiResponse::ok(
        service::create_org(&state, &context.access, req).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/orgs/{id}", permission = "org:read", summary = "部门详情", params(("id" = i64, Path, description = "部门 ID")), responses((status = 200, description = "部门详情", body = OrgView)), security(("auth_jwt" = [])), tag = "platform-orgs")]
pub async fn get_org(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<OrgView>> {
    Ok(ApiResponse::ok(
        service::get_org(&state.public_db, &context.access, id)
            .await?
            .into(),
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/orgs/{id}", permission = "org:manage", summary = "编辑部门", request_body = OrgRequest, params(("id" = i64, Path, description = "部门 ID")), responses((status = 200, description = "部门已更新", body = OrgView)), security(("auth_jwt" = [])), tag = "platform-orgs")]
pub async fn update_org(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(req): AppJson<OrgRequest>,
) -> AppResult<AuditedResponse<OrgView>> {
    let (model, audit) = service::update_org(&state, &context.access, id, req).await?;
    Ok(AuditedResponse(ApiResponse::ok(model), audit))
}

#[axboot_api_macro::api_route(delete, path = "/platform/orgs/{id}", permission = "org:manage", summary = "删除部门", params(("id" = i64, Path, description = "部门 ID")), responses((status = 200, description = "部门已删除")), security(("auth_jwt" = [])), tag = "platform-orgs")]
pub async fn delete_org(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::delete_org(&state, &context.access, id).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}
