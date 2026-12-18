//! 平台身份 HTTP API。

use super::service::{
    self, ChangeOwnPasswordRequest, CreatePlatformUserRequest, PlatformUserResponse,
    ResetPasswordRequest, UpdateOwnProfileRequest, UpdatePlatformUserRequest,
};
use crate::platform::context::PlatformRequestContext;
use crate::platform::modules::base::authorization::service::{IdsRequest, MeView};
use crate::shared::auth::{LoginRequest, LoginResponse};
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{ApiResponse, AppJson, AppQuery, AuditedResponse};
use axum::extract::{Path, State};

#[axboot_api_macro::api_route(post, path = "/platform/login", access = "public", request_body = LoginRequest,
    responses((status = 200, description = "Login successful", body = LoginResponse), (status = 401, description = "Invalid email or password")), tag = "platform-auth")]
pub async fn login(
    State(state): State<AppState>,
    AppJson(payload): AppJson<LoginRequest>,
) -> AppResult<ApiResponse<LoginResponse>> {
    Ok(ApiResponse::ok(service::login(&state, payload).await?))
}

#[axboot_api_macro::api_route(get, path = "/platform/me", access = "authenticated", summary = "当前平台用户资料",
    responses((status = 200, description = "当前登录用户", body = MeView),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-auth")]
pub async fn me(context: PlatformRequestContext) -> AppResult<ApiResponse<MeView>> {
    let roles = context.roles;
    Ok(ApiResponse::ok(MeView {
        id: context.user.id,
        org_id: context.user.org_id,
        username: context.user.username,
        email: context.user.email,
        phone: context.user.phone,
        name: context.user.name,
        avatar: context.user.avatar,
        roles: roles.into_iter().map(|role| role.name).collect(),
        enabled: context.user.enabled,
    }))
}

#[axboot_api_macro::api_route(put, path = "/platform/me", access = "authenticated", summary = "修改当前平台用户资料",
    request_body = UpdateOwnProfileRequest, responses((status = 200, description = "用户资料", body = MeView),
        (status = 400, description = "资料格式错误或邮箱手机号已存在"), (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-auth")]
pub async fn update_own_profile(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppJson(request): AppJson<UpdateOwnProfileRequest>,
) -> AppResult<AuditedResponse<MeView>> {
    let (user, audit) =
        service::update_own_profile(&state.public_db, context.user.id, request).await?;
    Ok(AuditedResponse(ApiResponse::ok(user), audit))
}

#[axboot_api_macro::api_route(put, path = "/platform/me/password", access = "authenticated", summary = "修改当前平台用户密码",
    request_body = ChangeOwnPasswordRequest,
    responses((status = 200, description = "密码修改成功"), (status = 400, description = "当前密码错误或新密码不符合要求"),
        (status = 401, description = "Missing or invalid JWT token")), security(("auth_jwt" = [])), tag = "platform-auth")]
pub async fn change_own_password(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppJson(req): AppJson<ChangeOwnPasswordRequest>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::change_own_password(&state.public_db, context.user.id, req).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/users", permission = "user:read", summary = "平台用户列表",
    responses((status = 200, description = "用户分页结果", body = Page<PlatformUserResponse>)), security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn list_users(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<PlatformUserResponse>>> {
    Ok(ApiResponse::ok(
        service::list_users(&state.public_db, &context.access, &q).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/users/{id}", permission = "user:read", summary = "平台用户详情",
    params(("id" = i64, Path, description = "用户雪花 ID")), responses((status = 200, description = "用户详情", body = PlatformUserResponse)), security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn get_user(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<PlatformUserResponse>> {
    Ok(ApiResponse::ok(
        service::get_user(&state.public_db, &context.access, id).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/users", permission = "user:manage", summary = "创建平台用户", request_body = CreatePlatformUserRequest,
    responses((status = 200, description = "创建成功", body = PlatformUserResponse)), security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn create_user(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppJson(payload): AppJson<CreatePlatformUserRequest>,
) -> AppResult<ApiResponse<PlatformUserResponse>> {
    Ok(ApiResponse::ok(
        service::create_user(&state.public_db, &context.user, payload).await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/users/{id}", permission = "user:manage", summary = "修改平台用户", params(("id" = i64, Path, description = "用户雪花 ID")),
    request_body = UpdatePlatformUserRequest, responses((status = 200, description = "用户已修改", body = PlatformUserResponse)), security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn update_user(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(payload): AppJson<UpdatePlatformUserRequest>,
) -> AppResult<AuditedResponse<PlatformUserResponse>> {
    let (user, audit) = service::update_user(
        &state.public_db,
        &context.user,
        &context.access,
        id,
        payload,
    )
    .await?;
    Ok(AuditedResponse(ApiResponse::ok(user), audit))
}

#[axboot_api_macro::api_route(delete, path = "/platform/users/{id}", permission = "user:manage", summary = "删除平台用户",
    params(("id" = i64, Path, description = "平台用户雪花 ID")),
    responses((status = 200, description = "平台用户删除成功"), (status = 400, description = "不能删除当前登录用户"), (status = 404, description = "平台用户不存在"), (status = 401, description = "Missing or invalid JWT token")), security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn delete_user(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::delete_user(&state.public_db, &context.user, &context.access, id).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[axboot_api_macro::api_route(get, path = "/platform/users/{id}/roles", permission = "user:read", summary = "平台用户角色列表",
    params(("id" = i64, Path, description = "用户雪花 ID")),
    responses((status = 200, description = "角色雪花 ID 列表", body = [String]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn get_user_roles(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<Vec<String>>> {
    let user =
        crate::platform::modules::base::identity::repository::find_by_id(&state.public_db, id)
            .await?;
    crate::platform::modules::base::organization::ensure_user_visible(&context.access, &user)?;
    let ids = crate::platform::modules::base::authorization::service::list_user_role_ids(
        &state.public_db,
        id,
    )
    .await?;
    Ok(ApiResponse::ok(crate::shared::id_json::to_json_strings(
        &ids,
    )))
}

#[axboot_api_macro::api_route(put, path = "/platform/users/{id}/roles", permission = "user:manage", summary = "设置平台用户角色",
    params(("id" = i64, Path, description = "用户雪花 ID")), request_body = IdsRequest,
    responses((status = 200, description = "角色分配成功"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn set_user_roles(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(req): AppJson<IdsRequest>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::set_user_roles(&state.public_db, &context.access, id, req.ids).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[axboot_api_macro::api_route(put, path = "/platform/users/{id}/unlock", permission = "user:manage", summary = "解锁平台用户", params(("id" = i64, Path, description = "平台用户雪花 ID")),
    responses((status = 200, description = "平台用户解锁成功"), (status = 404, description = "平台用户不存在"), (status = 401, description = "Missing or invalid JWT token")), security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn unlock_user(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::unlock_user(&state.public_db, &context.access, id).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[axboot_api_macro::api_route(put, path = "/platform/users/{id}/password", permission = "user:manage", summary = "重置平台用户密码",
    params(("id" = i64, Path, description = "用户雪花 ID")), request_body = ResetPasswordRequest,
    responses((status = 200, description = "密码重置成功"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-users")]
pub async fn reset_password(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(req): AppJson<ResetPasswordRequest>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::reset_password(&state.public_db, &context.access, id, req).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}
