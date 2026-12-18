//! 平台角色、菜单与当前用户访问信息 API。

use super::service::{self, IdsRequest, MeView, MenuRequest, MenuView, RoleRequest, RoleView};
use crate::platform::context::PlatformRequestContext;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::permission_catalog::{list_permission_catalog, PermissionCatalogItem};
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{ApiResponse, AppJson, AppQuery, AuditedResponse, ValidateRequest};
use axum::extract::{Path, State};
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Deserialize, utoipa::IntoParams, utoipa::ToSchema, axboot_api_macro::ValidateRequest,
)]
#[into_params(parameter_in = Query)]
#[validate_request(manual)]
pub struct MenuScopeQuery {
    /// 菜单归属：platform
    #[param(max_length = 20)]
    pub scope: Option<String>,
}

impl ValidateRequest for MenuScopeQuery {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        if self
            .scope
            .as_deref()
            .is_some_and(|scope| scope != "platform")
        {
            return Err(crate::shared::errors::AppError::Validation(
                "菜单归属只能是 platform".into(),
            ));
        }
        Ok(())
    }
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/roles", permission = "role:read", summary = "平台角色列表", responses((status = 200, description = "角色分页结果", body = Page<RoleView>)), security(("auth_jwt" = [])), tag = "platform-roles")]
pub async fn list_roles(
    State(state): State<AppState>,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Page<RoleView>>> {
    let (items, total) = service::list_roles(&state.public_db, &q).await?;
    Ok(ApiResponse::ok(Page::new(items, total)))
}

#[axboot_api_macro::api_route(post, path = "/platform/roles", permission = "role:manage", summary = "创建平台角色", request_body = RoleRequest, responses((status = 200, description = "角色已创建", body = RoleView)), security(("auth_jwt" = [])), tag = "platform-roles")]
pub async fn create_role(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppJson(req): AppJson<RoleRequest>,
) -> AppResult<ApiResponse<RoleView>> {
    Ok(ApiResponse::ok(
        service::create_role(&state.public_db, req, &context.access).await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/roles/{id}", permission = "role:manage", summary = "修改平台角色", params(("id" = i64, Path, description = "角色雪花 ID")), request_body = RoleRequest, responses((status = 200, description = "角色已修改", body = RoleView)), security(("auth_jwt" = [])), tag = "platform-roles")]
pub async fn update_role(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    Path(id): Path<i64>,
    AppJson(req): AppJson<RoleRequest>,
) -> AppResult<AuditedResponse<RoleView>> {
    let (role, audit) = service::update_role(&state.public_db, id, req, &context.access).await?;
    Ok(AuditedResponse(ApiResponse::ok(role), audit))
}

#[axboot_api_macro::api_route(delete, path = "/platform/roles/{id}", permission = "role:manage", summary = "删除平台角色", params(("id" = i64, Path, description = "角色雪花 ID")), responses((status = 200, description = "角色删除成功"), (status = 404, description = "角色不存在"), (status = 401, description = "Missing or invalid JWT token")), security(("auth_jwt" = [])), tag = "platform-roles")]
pub async fn delete_role(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::delete_role(&state.public_db, id).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/menus", permission = "menu:read", summary = "菜单目录列表", responses((status = 200, description = "菜单树", body = [MenuView])), security(("auth_jwt" = [])), tag = "platform-menus")]
pub async fn list_menus(
    State(state): State<AppState>,
    AppQuery(scope): AppQuery<MenuScopeQuery>,
    AppQuery(q): AppQuery<PageQuery>,
) -> AppResult<ApiResponse<Vec<MenuView>>> {
    Ok(ApiResponse::ok(
        service::list_menus(&state.public_db, scope.scope.as_deref(), &q).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/menus", permission = "menu:manage", summary = "创建菜单", params(("scope" = Option<String>, Query, description = "platform")), request_body = MenuRequest, responses((status = 200, description = "菜单已创建", body = MenuView)), security(("auth_jwt" = [])), tag = "platform-menus")]
pub async fn create_menu(
    State(state): State<AppState>,
    AppQuery(q): AppQuery<MenuScopeQuery>,
    AppJson(req): AppJson<MenuRequest>,
) -> AppResult<ApiResponse<MenuView>> {
    Ok(ApiResponse::ok(
        service::create_menu(
            &state.public_db,
            req,
            q.scope.as_deref().unwrap_or("platform"),
        )
        .await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/menus/{id}", permission = "menu:manage", summary = "修改菜单", params(("id" = i64, Path, description = "菜单雪花 ID")), request_body = MenuRequest, responses((status = 200, description = "菜单已修改", body = MenuView)), security(("auth_jwt" = [])), tag = "platform-menus")]
pub async fn update_menu(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppJson(req): AppJson<MenuRequest>,
) -> AppResult<AuditedResponse<MenuView>> {
    let (menu, audit) = service::update_menu(&state.public_db, id, req).await?;
    Ok(AuditedResponse(ApiResponse::ok(menu), audit))
}

#[axboot_api_macro::api_route(delete, path = "/platform/menus/{id}", permission = "menu:manage", summary = "删除菜单", params(("id" = i64, Path, description = "菜单雪花 ID")), responses((status = 200, description = "菜单删除成功"), (status = 400, description = "存在子菜单，请先删除子菜单"), (status = 404, description = "菜单不存在"), (status = 401, description = "Missing or invalid JWT token")), security(("auth_jwt" = [])), tag = "platform-menus")]
pub async fn delete_menu(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::delete_menu(&state.public_db, id).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[axboot_api_macro::api_route(get, path = "/platform/roles/{id}/menus", permission = "role:read", summary = "平台角色菜单列表",
    params(("id" = i64, Path, description = "角色雪花 ID")),
    responses((status = 200, description = "菜单雪花 ID 列表", body = [String]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-roles")]
pub async fn get_role_menus(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<Vec<String>>> {
    let ids = service::list_role_menu_ids(&state.public_db, id).await?;
    Ok(ApiResponse::ok(crate::shared::id_json::to_json_strings(
        &ids,
    )))
}

#[axboot_api_macro::api_route(put, path = "/platform/roles/{id}/menus", permission = "role:manage", summary = "设置平台角色菜单",
    params(("id" = i64, Path, description = "角色雪花 ID")), request_body = IdsRequest,
    responses((status = 200, description = "菜单分配成功"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-roles")]
pub async fn set_role_menus(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    AppJson(req): AppJson<IdsRequest>,
) -> AppResult<AuditedResponse<serde_json::Value>> {
    let audit = service::set_role_menus(&state.public_db, id, req.ids).await?;
    Ok(AuditedResponse(ApiResponse::empty(), audit))
}

#[derive(
    Debug, Deserialize, utoipa::IntoParams, utoipa::ToSchema, axboot_api_macro::ValidateRequest,
)]
#[into_params(parameter_in = Query)]
pub struct PermissionCatalogQuery {
    /// 权限归属：platform
    #[schema(required = true, max_length = 20)]
    pub scope: String,
}

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/permission-catalog", permission = "menu:read", summary = "平台权限目录",
    responses((status = 200, description = "路由权限与按钮绑定", body = [PermissionCatalogItem]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-menus")]
pub async fn permission_catalog(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<PermissionCatalogQuery>,
) -> AppResult<ApiResponse<Vec<PermissionCatalogItem>>> {
    Ok(ApiResponse::ok(
        list_permission_catalog(&state.public_db, &query.scope).await?,
    ))
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MyAccessView {
    pub user: MeView,
    pub menus: Vec<MenuView>,
    pub permissions: Vec<String>,
}

#[axboot_api_macro::api_route(get, path = "/platform/my-access", access = "authenticated", summary = "当前平台用户访问信息",
    responses((status = 200, description = "用户、可见菜单与按钮权限", body = MyAccessView),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-auth")]
pub async fn my_access(context: PlatformRequestContext) -> AppResult<ApiResponse<MyAccessView>> {
    Ok(ApiResponse::ok(MyAccessView {
        user: MeView {
            id: context.user.id,
            org_id: context.user.org_id,
            username: context.user.username,
            email: context.user.email,
            phone: context.user.phone,
            name: context.user.name,
            avatar: context.user.avatar,
            roles: context.roles.into_iter().map(|role| role.name).collect(),
            enabled: context.user.enabled,
        },
        menus: context.menus,
        permissions: context.permissions,
    }))
}
