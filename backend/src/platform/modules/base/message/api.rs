//! 平台端消息中心 HTTP 接口（全部 `/platform/...`）。
//!
//! 收件箱 6 个（登录即可）+ 管理端 10 个（公告 / 模板 / 投递 / 通道测试）+ WS 票据 1 个；
//! WebSocket 升级 handler 见 [`super::ws`]。

use crate::platform::context::PlatformRequestContext;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::message::dto::*;
use crate::shared::message::service;
use crate::shared::query::page::Page;
use crate::shared::response::{ApiResponse, AppJson, AppQuery};
use axum::extract::{Path, State};

// ============================================================================
// 收件箱（登录即可）
// ============================================================================

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/messages", access = "authenticated", summary = "我的消息收件箱列表",
    responses((status = 200, description = "消息分页结果", body = Page<MessageView>),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn list_messages(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<MessageListQuery>,
    ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<Page<MessageView>>> {
    Ok(ApiResponse::ok(
        service::list_inbox(&state, ctx.user.id, &query).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/messages/unread-count", access = "authenticated", summary = "未读消息计数",
    responses((status = 200, description = "未读计数", body = UnreadCountView),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn unread_count(
    State(state): State<AppState>,
    ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<UnreadCountView>> {
    let count = service::unread_count(&state, ctx.user.id).await?;
    Ok(ApiResponse::ok(UnreadCountView { count }))
}

#[axboot_api_macro::api_route(get, path = "/platform/messages/{id}", access = "authenticated", summary = "消息详情（自动标记已读）",
    params(("id" = i64, Path, description = "消息 ID")),
    responses((status = 200, description = "消息详情", body = MessageView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 404, description = "消息不存在")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn get_message(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<MessageView>> {
    Ok(ApiResponse::ok(
        service::get_inbox_message(&state, ctx.user.id, id).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/messages/{id}/read", access = "authenticated", summary = "标记单条消息已读",
    params(("id" = i64, Path, description = "消息 ID")),
    responses((status = 200, description = "已标记已读"),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn mark_read(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<()>> {
    service::mark_read(&state, ctx.user.id, id).await?;
    Ok(ApiResponse::ok(()))
}

#[axboot_api_macro::api_route(post, path = "/platform/messages/read-all", access = "authenticated", summary = "全部标记已读",
    request_body = ReadAllRequest,
    responses((status = 200, description = "已读条数", body = u64),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn mark_all_read(
    State(state): State<AppState>,
    ctx: PlatformRequestContext,
    AppJson(request): AppJson<ReadAllRequest>,
) -> AppResult<ApiResponse<u64>> {
    let affected = service::mark_all_read(&state, ctx.user.id, &request).await?;
    Ok(ApiResponse::ok(affected))
}

#[axboot_api_macro::api_route(delete, path = "/platform/messages/{id}", access = "authenticated", summary = "删除（隐藏）我的消息",
    params(("id" = i64, Path, description = "消息 ID")),
    responses((status = 200, description = "已隐藏"),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn delete_message(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<()>> {
    service::hide_message(&state, ctx.user.id, id).await?;
    Ok(ApiResponse::ok(()))
}

// ============================================================================
// 公告发布 / 撤回（message:announcement）
// ============================================================================

#[axboot_api_macro::api_route(post, path = "/platform/messages/announcements", permission = "message:announcement", summary = "发布平台公告",
    request_body = AnnouncementRequest,
    responses((status = 200, description = "发布结果", body = PublishResult),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn publish_announcement(
    State(state): State<AppState>,
    ctx: PlatformRequestContext,
    AppJson(request): AppJson<AnnouncementRequest>,
) -> AppResult<ApiResponse<PublishResult>> {
    let actor_name = ctx
        .user
        .name
        .clone()
        .unwrap_or_else(|| ctx.user.username.clone());
    let result = service::publish_announcement(&state, ctx.user.id, &actor_name, &request).await?;
    Ok(ApiResponse::ok(result))
}

#[axboot_api_macro::api_route(post, path = "/platform/messages/{id}/revoke", permission = "message:announcement", summary = "撤回平台公告",
    params(("id" = i64, Path, description = "消息 ID")),
    responses((status = 200, description = "已撤回"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden"),
        (status = 404, description = "消息不存在")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn revoke_announcement(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<()>> {
    service::revoke_announcement(&state, id).await?;
    Ok(ApiResponse::ok(()))
}

#[axboot_api_macro::api_route(get, path = "/platform/messages/recipient-options", permission = "message:announcement", summary = "公告收件人选项（平台用户）",
    responses((status = 200, description = "三类收件主体选项", body = service::RecipientOptionsView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn list_recipient_options(
    State(state): State<AppState>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<service::RecipientOptionsView>> {
    Ok(ApiResponse::ok(service::list_recipient_options(&state).await?))
}

#[axboot_api_macro::api_route(get, path = "/platform/messages/miniapp-templates", permission = "message:announcement", summary = "公告可选小程序订阅模板",
    responses((status = 200, description = "小程序订阅模板选项", body = [service::MiniappTemplateOption]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn list_miniapp_templates(
    State(state): State<AppState>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<Vec<service::MiniappTemplateOption>>> {
    Ok(ApiResponse::ok(service::list_miniapp_templates(&state).await?))
}

// ============================================================================
// 消息模板（message:template）
// ============================================================================

#[axboot_api_macro::api_route(get, path = "/platform/message-templates", permission = "message:template", summary = "消息模板列表",
    responses((status = 200, description = "模板列表", body = [TemplateView]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn list_templates(
    State(state): State<AppState>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<Vec<TemplateView>>> {
    Ok(ApiResponse::ok(service::list_templates(&state).await?))
}

#[axboot_api_macro::api_route(post, path = "/platform/message-templates", permission = "message:template", summary = "新建消息模板",
    request_body = TemplateRequest,
    responses((status = 200, description = "新建结果", body = TemplateView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn create_template(
    State(state): State<AppState>,
    _ctx: PlatformRequestContext,
    AppJson(request): AppJson<TemplateRequest>,
) -> AppResult<ApiResponse<TemplateView>> {
    Ok(ApiResponse::ok(
        service::create_template(&state, &request).await?,
    ))
}

#[axboot_api_macro::api_route(put, path = "/platform/message-templates/{id}", permission = "message:template", summary = "修改消息模板",
    params(("id" = i64, Path, description = "模板 ID")),
    request_body = TemplateRequest,
    responses((status = 200, description = "修改结果", body = TemplateView),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden"),
        (status = 404, description = "模板不存在")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn update_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _ctx: PlatformRequestContext,
    AppJson(request): AppJson<TemplateRequest>,
) -> AppResult<ApiResponse<TemplateView>> {
    Ok(ApiResponse::ok(
        service::update_template(&state, id, &request).await?,
    ))
}

#[axboot_api_macro::api_route(delete, path = "/platform/message-templates/{id}", permission = "message:template", summary = "删除消息模板",
    params(("id" = i64, Path, description = "模板 ID")),
    responses((status = 200, description = "已删除"),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden"),
        (status = 404, description = "模板不存在")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn delete_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<()>> {
    service::delete_template(&state, id).await?;
    Ok(ApiResponse::ok(()))
}

// ============================================================================
// 投递记录（message:delivery）
// ============================================================================

#[axboot_api_macro::query_params]
#[axboot_api_macro::api_route(get, path = "/platform/message-deliveries", permission = "message:delivery", summary = "投递记录分页列表",
    responses((status = 200, description = "投递记录分页", body = Page<DeliveryView>),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn list_deliveries(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<DeliveryQuery>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<Page<DeliveryView>>> {
    Ok(ApiResponse::ok(
        service::list_deliveries(&state, &query).await?,
    ))
}

#[axboot_api_macro::api_route(get, path = "/platform/message-deliveries/{id}/logs", permission = "message:delivery", summary = "投递尝试日志",
    params(("id" = i64, Path, description = "投递任务 ID")),
    responses((status = 200, description = "投递日志列表", body = [DeliveryLogView]),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn list_delivery_logs(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<Vec<DeliveryLogView>>> {
    Ok(ApiResponse::ok(
        service::list_delivery_logs(&state, id).await?,
    ))
}

#[axboot_api_macro::api_route(post, path = "/platform/message-deliveries/{id}/retry", permission = "message:delivery", summary = "手动重试投递任务",
    params(("id" = i64, Path, description = "投递任务 ID")),
    responses((status = 200, description = "已重新入队", body = RetryResult),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden"),
        (status = 404, description = "任务不存在")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn retry_delivery(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<RetryResult>> {
    Ok(ApiResponse::ok(service::retry_delivery(&state, id).await?))
}

// ============================================================================
// 通道连通性测试（platform_settings:edit）
// ============================================================================

#[axboot_api_macro::api_route(post, path = "/platform/message-push-configs/{channel}/test", permission = "platform_settings:edit", summary = "推送通道连通性测试",
    params(("channel" = String, Path, description = "渠道：wecom/dingtalk/sms/miniapp")),
    request_body = TestChannelRequest,
    responses((status = 200, description = "测试结果", body = ChannelTestResult),
        (status = 401, description = "Missing or invalid JWT token"), (status = 403, description = "Forbidden")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn test_push_channel(
    State(state): State<AppState>,
    Path(channel): Path<String>,
    _ctx: PlatformRequestContext,
    AppJson(request): AppJson<TestChannelRequest>,
) -> AppResult<ApiResponse<ChannelTestResult>> {
    Ok(ApiResponse::ok(
        service::test_push_channel(&state, &channel, &request).await?,
    ))
}

// ============================================================================
// WebSocket 票据
// ============================================================================

#[axboot_api_macro::api_route(post, path = "/platform/message-ws-tickets", access = "authenticated", summary = "签发消息中心 WebSocket 一次性票据",
    responses((status = 200, description = "票据", body = MessageTicketView),
        (status = 401, description = "Missing or invalid JWT token")),
    security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn issue_ws_ticket(
    State(_state): State<AppState>,
    ctx: PlatformRequestContext,
) -> AppResult<ApiResponse<MessageTicketView>> {
    Ok(ApiResponse::ok(service::issue_ws_ticket(ctx.user.id)))
}

#[cfg(test)]
mod route_contract_tests {
    use crate::shared::routes::{RouteAccess, RouteRegistration, RouteScope};
    use std::collections::BTreeSet;

    fn access_key(access: RouteAccess) -> String {
        match access {
            RouteAccess::Public => "public".to_string(),
            RouteAccess::Authenticated => "authenticated".to_string(),
            RouteAccess::Permission(code) => format!("perm:{code}"),
        }
    }

    /// 契约 2.2：收件箱 6 + 收件箱导出 1 + ws-ticket 1 + 管理端 10 + 模板导入导出 3 + 投递导出 1 = 22 个 HTTP handler，
    /// 外加 1 个 WS 升级 handler（`GET /platform/messages/ws`），共 18 条注册。
    #[test]
    fn message_center_routes_match_contract() {
        let actual: BTreeSet<(String, String, String, bool)> =
            inventory::iter::<RouteRegistration>()
                .filter(|registration| registration.scope == RouteScope::Platform)
                .filter(|registration| {
                    registration.path.starts_with("/platform/messages")
                        || registration.path.starts_with("/platform/message-")
                })
                .map(|registration| {
                    (
                        registration.method.as_str().to_string(),
                        registration.path.to_string(),
                        access_key(registration.access),
                        registration.skip_operation_log,
                    )
                })
                .collect();

        let expected: BTreeSet<(String, String, String, bool)> = [
            // 收件箱 6（登录即可）
            ("GET", "/platform/messages", "authenticated", false),
            // 收件箱导出 1（同样是「我的消息」，登录即可）
            ("GET", "/platform/messages/export", "authenticated", false),
            (
                "GET",
                "/platform/messages/unread-count",
                "authenticated",
                false,
            ),
            ("GET", "/platform/messages/{id}", "authenticated", false),
            (
                "POST",
                "/platform/messages/{id}/read",
                "authenticated",
                false,
            ),
            (
                "POST",
                "/platform/messages/read-all",
                "authenticated",
                false,
            ),
            ("DELETE", "/platform/messages/{id}", "authenticated", false),
            // 公告 2（权限 message:announcement，含 revoke）
            (
                "POST",
                "/platform/messages/announcements",
                "perm:message:announcement",
                false,
            ),
            (
                "POST",
                "/platform/messages/{id}/revoke",
                "perm:message:announcement",
                false,
            ),
            // 公告收件人选项 1（权限 message:announcement）
            (
                "GET",
                "/platform/messages/recipient-options",
                "perm:message:announcement",
                false,
            ),
            // 小程序订阅模板选项 1（权限 message:announcement）
            (
                "GET",
                "/platform/messages/miniapp-templates",
                "perm:message:announcement",
                false,
            ),
            // 模板 4（权限 message:template）
            (
                "GET",
                "/platform/message-templates",
                "perm:message:template",
                false,
            ),
            (
                "POST",
                "/platform/message-templates",
                "perm:message:template",
                false,
            ),
            (
                "PUT",
                "/platform/message-templates/{id}",
                "perm:message:template",
                false,
            ),
            (
                "DELETE",
                "/platform/message-templates/{id}",
                "perm:message:template",
                false,
            ),
            // 模板导入导出 3（权限 message:template）
            (
                "GET",
                "/platform/message-templates/export",
                "perm:message:template",
                false,
            ),
            (
                "GET",
                "/platform/message-templates/import-template",
                "perm:message:template",
                false,
            ),
            (
                "POST",
                "/platform/message-templates/import",
                "perm:message:template",
                false,
            ),
            // 投递 3（权限 message:delivery）
            (
                "GET",
                "/platform/message-deliveries",
                "perm:message:delivery",
                false,
            ),
            // 投递记录导出 1
            (
                "GET",
                "/platform/message-deliveries/export",
                "perm:message:delivery",
                false,
            ),
            (
                "GET",
                "/platform/message-deliveries/{id}/logs",
                "perm:message:delivery",
                false,
            ),
            (
                "POST",
                "/platform/message-deliveries/{id}/retry",
                "perm:message:delivery",
                false,
            ),
            // 通道测试 1（权限 platform_settings:edit，与 settings 模块一致）
            (
                "POST",
                "/platform/message-push-configs/{channel}/test",
                "perm:platform_settings:edit",
                false,
            ),
            // WS 票据 1
            (
                "POST",
                "/platform/message-ws-tickets",
                "authenticated",
                false,
            ),
            // WS 升级 handler（public + 跳过操作日志，票据自校验）
            ("GET", "/platform/messages/ws", "public", true),
        ]
        .into_iter()
        .map(|(method, path, access, skip)| {
            (
                method.to_string(),
                path.to_string(),
                access.to_string(),
                skip,
            )
        })
        .collect();

        assert_eq!(actual, expected, "消息中心路由与接口契约 2.2 不一致");
        assert_eq!(
            actual.len(),
            25,
            "应为 24 个 HTTP handler + 1 个 WS 升级 handler"
        );
    }
}
