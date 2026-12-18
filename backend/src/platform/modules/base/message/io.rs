//! 消息中心的导入导出入口。
//!
//! 三个页面的差异决定了接法：
//! - 消息模板是单表实体 → 走 `shared::grid` 的通用引擎（导出 / 模板 / 导入三件套）。
//! - 消息中心是「按当前账号」的收件箱（messages ⋈ message_recipients），发送记录是聚合视图，
//!   两者都不可当纯实体导出，因此复用列表服务取数、在模块内渲染列，再交给公共层做 CSV 编码。

use crate::platform::context::PlatformRequestContext;
use crate::shared::db::AppState;
use crate::shared::errors::AppResult;
use crate::shared::grid::export::{format_naive_utc, resolve_timezone};
use crate::shared::grid::{ExportQuery, GridEntity, ImportQuery, ImportReport};
use crate::shared::message::dto::{DeliveryQuery, MessageListQuery};
use crate::shared::message::{models::message_template, service};
use crate::shared::query::DynamicFilterColumn;
use crate::shared::response::{ApiResponse, AppQuery};
use crate::shared::table_meta::TableMeta;
use axum::extract::{Multipart, State};
use axum::response::Response;
use chrono_tz::Tz;
use sea_orm::{ColumnTrait, Iterable, RelationTrait};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

const EXPORT_BATCH: u64 = 1000;
const MAX_EXPORT_ROWS: u64 = crate::shared::grid::export::MAX_EXPORT_ROWS;

const CATEGORY_LABELS: &[(&str, &str)] = &[
    ("system", "系统通知"),
    ("announcement", "公告"),
    ("todo", "待办"),
];
const LEVEL_LABELS: &[(&str, &str)] = &[("info", "普通"), ("warning", "提醒"), ("critical", "紧急")];
const CHANNEL_LABELS: &[(&str, &str)] = &[
    ("inapp", "站内信"),
    ("wecom", "企业微信"),
    ("dingtalk", "钉钉"),
    ("sms", "短信"),
    ("miniapp", "小程序订阅消息"),
];
const DELIVERY_STATUS_LABELS: &[(&str, &str)] = &[
    ("pending", "待发送"),
    ("sending", "发送中"),
    ("retry", "待重试"),
    ("success", "成功"),
    ("failed", "失败"),
    ("skipped", "已跳过"),
];

fn label_of(labels: &[(&str, &str)], code: &str) -> String {
    labels
        .iter()
        .find(|(value, _)| *value == code)
        .map(|(_, text)| text.to_string())
        .unwrap_or_else(|| code.to_string())
}

// ============================================================================
// 消息中心（收件箱）：登录即可导出自己的消息
// ============================================================================

#[derive(Debug, Clone, Deserialize, IntoParams, ToSchema)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct InboxExportQuery {
    pub keyword: Option<String>,
    pub category: Option<String>,
    pub read_status: Option<String>,
    pub created_at_start: Option<String>,
    pub created_at_end: Option<String>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
    /// IANA 时区名；缺省按平台默认（Asia/Shanghai）
    pub tz: Option<String>,
}

impl crate::shared::response::ValidateRequest for InboxExportQuery {
    fn validate_request(&self) -> AppResult<()> {
        Ok(())
    }
}

#[axboot_api_macro::api_route(get, path = "/platform/messages/export", access = "authenticated", summary = "导出消息中心 CSV",
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn export_inbox(
    State(state): State<AppState>,
    context: PlatformRequestContext,
    AppQuery(query): AppQuery<InboxExportQuery>,
) -> AppResult<Response> {
    let user_id = context.user.id;
    let list_query = MessageListQuery {
        page: 1,
        page_size: EXPORT_BATCH,
        all: false,
        sort_by: query.sort_by.clone(),
        sort_order: query.sort_order.clone(),
        filters: None,
        keyword: query.keyword.clone(),
        category: query.category.clone(),
        read_status: query.read_status.clone(),
        created_at_start: query.created_at_start.clone(),
        created_at_end: query.created_at_end.clone(),
    };
    let tz = resolve_timezone(query.tz.as_deref(), None);

    let items = collect_inbox(&state, user_id, &list_query, tz).await?;
    crate::shared::grid::export_rendered(
        "消息中心",
        &["标题", "分类", "级别", "发送方", "已读状态", "接收时间"],
        &items,
    )
}

async fn collect_inbox(
    state: &AppState,
    user_id: i64,
    base: &MessageListQuery,
    tz: Tz,
) -> AppResult<Vec<Vec<String>>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut page = 1u64;
    loop {
        let mut query = base.clone();
        query.page = page;
        query.page_size = EXPORT_BATCH;
        let result = service::list_inbox(state, user_id, &query).await?;
        let total = result.total;
        for item in &result.items {
            rows.push(vec![
                item.title.clone(),
                label_of(CATEGORY_LABELS, &item.category),
                label_of(LEVEL_LABELS, &item.level),
                item.sender_name.clone(),
                if item.read_at.is_some() { "已读".into() } else { "未读".into() },
                format_naive_utc(item.created_at, tz),
            ]);
        }
        if result.items.is_empty() || rows.len() as u64 >= total {
            break;
        }
        if rows.len() as u64 > MAX_EXPORT_ROWS {
            return Err(crate::shared::grid::export_limit_error(MAX_EXPORT_ROWS));
        }
        page += 1;
    }
    Ok(rows)
}

// ============================================================================
// 发送记录：投递任务列表导出（权限 message:delivery）
// ============================================================================

#[derive(Debug, Clone, Deserialize, IntoParams, ToSchema)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct DeliveryExportQuery {
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub channel: Option<String>,
    pub created_at_start: Option<String>,
    pub created_at_end: Option<String>,
    pub tz: Option<String>,
}

impl crate::shared::response::ValidateRequest for DeliveryExportQuery {
    fn validate_request(&self) -> AppResult<()> {
        Ok(())
    }
}

#[axboot_api_macro::api_route(get, path = "/platform/message-deliveries/export", permission = "message:delivery", summary = "导出投递记录 CSV",
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn export_deliveries(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    AppQuery(query): AppQuery<DeliveryExportQuery>,
) -> AppResult<Response> {
    let list_query = DeliveryQuery {
        page: 1,
        page_size: EXPORT_BATCH,
        all: false,
        keyword: query.keyword.clone(),
        filters: None,
        status: query.status.clone(),
        channel: query.channel.clone(),
        created_at_start: query.created_at_start.clone(),
        created_at_end: query.created_at_end.clone(),
    };
    let tz = resolve_timezone(query.tz.as_deref(), None);

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut page = 1u64;
    loop {
        let mut batch = list_query.clone();
        batch.page = page;
        batch.page_size = EXPORT_BATCH;
        let result = service::list_deliveries(&state, &batch).await?;
        let total = result.total;
        for item in &result.items {
            rows.push(vec![
                item.title.clone(),
                label_of(CHANNEL_LABELS, &item.channel),
                label_of(DELIVERY_STATUS_LABELS, &item.status),
                item.attempts.to_string(),
                item.last_error.clone(),
                format_naive_utc(item.created_at, tz),
            ]);
        }
        if result.items.is_empty() || rows.len() as u64 >= total {
            break;
        }
        if rows.len() as u64 > MAX_EXPORT_ROWS {
            return Err(crate::shared::grid::export_limit_error(MAX_EXPORT_ROWS));
        }
        page += 1;
    }

    crate::shared::grid::export_rendered(
        "发送记录",
        &["标题", "通道", "投递状态", "尝试次数", "最近错误", "时间"],
        &rows,
    )
}

// ============================================================================
// 消息模板：单表实体，走通用引擎（导出 / 模板 / 导入）
// ============================================================================

#[axboot_api_macro::api_route(get, path = "/platform/message-templates/export", permission = "message:template", summary = "导出消息模板 CSV",
    params(("keyword" = Option<String>, Query, description = "关键字"), ("tz" = Option<String>, Query, description = "IANA 时区")),
    responses((status = 200, description = "CSV 文件")), security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn export_templates(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    AppQuery(query): AppQuery<ExportQuery>,
) -> AppResult<Response> {
    crate::shared::grid::export_csv::<message_template::Entity>(&state, None, None, None, &query).await
}

#[axboot_api_macro::api_route(get, path = "/platform/message-templates/import-template", permission = "message:template", summary = "下载消息模板导入模板",
    responses((status = 200, description = "xlsx 模板")), security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn template_import_template(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
) -> AppResult<Response> {
    crate::shared::grid::template_xlsx::<message_template::Entity>(&state, None).await
}

#[axboot_api_macro::api_route(post, path = "/platform/message-templates/import", permission = "message:template", summary = "导入消息模板",
    params(("dryRun" = Option<bool>, Query, description = "只校验不写库")),
    responses((status = 200, description = "导入报告", body = ImportReport)), security(("auth_jwt" = [])), tag = "platform-message")]
pub async fn import_templates(
    State(state): State<AppState>,
    _context: PlatformRequestContext,
    AppQuery(query): AppQuery<ImportQuery>,
    multipart: Multipart,
) -> AppResult<ApiResponse<ImportReport>> {
    Ok(ApiResponse::ok(
        crate::shared::grid::import_rows::<message_template::Entity>(&state, None, None, &query, multipart)
            .await?,
    ))
}

/// 编译期断言：模板实体满足通用导入导出所需的全部约束。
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
    assert_bounds::<message_template::Entity>();
};
