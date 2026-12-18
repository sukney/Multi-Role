//! 消息中心请求 / 响应 DTO。
//!
//! 字段名严格对齐接口契约：Rust 字段使用 snake_case，经 `#[serde(rename_all = "camelCase")]`
//! 序列化为前端使用的 camelCase；雪花 ID 统一序列化为字符串。

use crate::shared::errors::{AppError, AppResult};
use crate::shared::response::ValidateRequest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};

fn default_page() -> u64 {
    1
}
fn default_page_size() -> u64 {
    20
}

/// 收件箱列表查询（`MessageListQuery`）。
#[derive(Debug, Clone, Deserialize, IntoParams, ToSchema)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct MessageListQuery {
    #[serde(default = "default_page")]
    pub page: u64,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
    /// 前端 DataTable 通用字段：当前收件箱默认返回全部未隐藏消息，保留以兼容 wire。
    #[allow(dead_code)]
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub sort_by: Option<String>,
    #[serde(default)]
    pub sort_order: Option<String>,
    /// 前端 DataTable 通用过滤块：当前后端按显式字段过滤，保留以兼容 wire。
    #[allow(dead_code)]
    #[serde(default)]
    pub filters: Option<String>,
    #[serde(default)]
    pub keyword: Option<String>,
    /// 消息分类精确匹配。
    #[serde(default)]
    pub category: Option<String>,
    /// 已读状态：unread / read。
    #[serde(default)]
    pub read_status: Option<String>,
    #[serde(default)]
    pub created_at_start: Option<String>,
    #[serde(default)]
    pub created_at_end: Option<String>,
}

impl MessageListQuery {
    pub fn page(&self) -> u64 {
        self.page.max(1)
    }
    pub fn page_size(&self) -> u64 {
        self.page_size.clamp(1, 1000)
    }
    pub fn keyword_trimmed(&self) -> Option<&str> {
        self.keyword
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
    pub fn category_trimmed(&self) -> Option<&str> {
        self.category
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
    pub fn read_status(&self) -> Option<&str> {
        self.read_status
            .as_deref()
            .map(str::trim)
            .filter(|value| matches!(*value, "unread" | "read"))
    }
}

impl ValidateRequest for MessageListQuery {}

/// 收件箱消息视图。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    #[serde(with = "crate::shared::id_json")]
    pub id: i64,
    pub category: String,
    pub level: String,
    pub title: String,
    pub content: String,
    pub source_type: String,
    pub biz_type: String,
    pub biz_id: String,
    pub jump_url: String,
    pub sender_name: String,
    pub status: String,
    pub read_at: Option<chrono::NaiveDateTime>,
    pub hidden_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    pub published_at: Option<chrono::NaiveDateTime>,
}

/// 未读计数。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnreadCountView {
    pub count: i64,
}

/// 全部已读请求（可按创建时间范围过滤）。
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadAllRequest {
    #[serde(default)]
    pub created_at_start: Option<String>,
    #[serde(default)]
    pub created_at_end: Option<String>,
}

impl ValidateRequest for ReadAllRequest {}

/// 收件人选择器：`all` 全体启用用户；`role` 角色 id；`org` 部门 id；`users` 指定用户 id。
///
/// 跨体系定向推送时优先使用 [`RecipientSelector::targets`]：可混合指定平台后台用户、
/// 小程序账号（司机/企业管理员）与企业资金账户；`targets` 非空时忽略 `kind/ids`。
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipientSelector {
    pub kind: String,
    #[serde(default, with = "crate::shared::id_json::sequence")]
    pub ids: Vec<i64>,
    #[serde(default)]
    pub include_children: bool,
    /// 收件目标（框架内置只支持平台后台用户）；非空时优先于 kind/ids。
    #[serde(default)]
    pub targets: Vec<RecipientTarget>,
}

/// 收件目标：`user_type` 取 platform（业务可扩展自有账号体系）。
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipientTarget {
    /// platform=platform_users
    pub user_type: String,
    #[serde(default, with = "crate::shared::id_json::sequence")]
    pub ids: Vec<i64>,
}

impl RecipientSelector {
    pub fn kind(&self) -> &str {
        self.kind.trim()
    }

    /// 是否走跨体系 targets 解析。
    pub fn has_targets(&self) -> bool {
        !self.targets.is_empty()
    }
}

/// 发布公告请求。
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnnouncementRequest {
    pub title: String,
    pub content: String,
    #[serde(default = "default_level")]
    pub level: String,
    #[serde(default = "default_channels")]
    pub channels: Vec<String>,
    /// 分类：system / business / announcement，缺省 announcement。
    #[serde(default)]
    pub category: Option<String>,
    /// 点击消息后的跳转地址（站内路由或外链）。
    #[serde(default)]
    pub jump_url: Option<String>,
    /// 模板变量：正文/标题里的 {{name}} 占位符按此渲染，短信模板参数也取它。
    #[serde(default)]
    pub variables: Option<serde_json::Value>,
    /// 小程序订阅消息模板编码（仅 channels 含 miniapp 时生效）；
    /// 为空时使用通道默认模板（顶层 template_id 或 templates 中默认/首个启用项）。
    #[serde(default)]
    pub miniapp_template_code: Option<String>,
    pub recipient: RecipientSelector,
    #[serde(default)]
    pub expires_at: Option<String>,
}

fn default_level() -> String {
    "info".to_string()
}
fn default_channels() -> Vec<String> {
    vec!["inapp".to_string()]
}

impl ValidateRequest for AnnouncementRequest {
    fn validate_request(&self) -> AppResult<()> {
        if self.title.trim().is_empty() {
            return Err(AppError::Validation("消息标题不能为空".into()));
        }
        if self.title.chars().count() > 200 {
            return Err(AppError::Validation("消息标题不能超过 200 个字符".into()));
        }
        if self.content.trim().is_empty() {
            return Err(AppError::Validation("消息内容不能为空".into()));
        }
        if self.channels.is_empty() {
            return Err(AppError::Validation("至少选择一个投递渠道".into()));
        }
        for channel in &self.channels {
            if !matches!(channel.as_str(), "inapp" | "wecom" | "dingtalk" | "sms" | "miniapp") {
                return Err(AppError::Validation(format!("不支持的投递渠道：{channel}")));
            }
        }
        if let Some(code) = self
            .miniapp_template_code
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
        {
            if code.chars().count() > 100 {
                return Err(AppError::Validation("小程序模板编码不能超过 100 个字符".into()));
            }
        }
        if let Some(category) = self
            .category
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            if !matches!(category, "system" | "announcement" | "todo") {
                return Err(AppError::Validation(format!(
                    "不支持的消息分类：{category}"
                )));
            }
        }
        if let Some(jump_url) = self
            .jump_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
        {
            if jump_url.chars().count() > 500 {
                return Err(AppError::Validation("跳转地址不能超过 500 个字符".into()));
            }
        }
        if let Some(variables) = &self.variables {
            if !variables.is_object() && !variables.is_null() {
                return Err(AppError::Validation("模板变量必须是 JSON 对象".into()));
            }
        }
        if self.recipient.has_targets() {
            for target in &self.recipient.targets {
                if !matches!(target.user_type.as_str(), "platform") {
                    return Err(AppError::Validation(format!(
                        "不支持的收件人主体类型：{}",
                        target.user_type
                    )));
                }
                if target.ids.is_empty() {
                    return Err(AppError::Validation("收件目标缺少 ID 列表".into()));
                }
            }
            return Ok(());
        }
        match self.recipient.kind() {
            "all" => {}
            "role" | "org" | "users" => {
                if self.recipient.ids.is_empty() {
                    return Err(AppError::Validation("收件人选择器缺少 ID 列表".into()));
                }
            }
            other => {
                return Err(AppError::Validation(format!("不支持的收件人类型：{other}")));
            }
        }
        Ok(())
    }
}

/// 发布结果。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublishResult {
    #[serde(with = "crate::shared::id_json")]
    pub message_id: i64,
    pub recipient_count: u64,
    pub delivery_count: u64,
    pub created_at: chrono::NaiveDateTime,
}

/// 模板新建 / 修改请求。
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRequest {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
    pub title_template: String,
    pub content_template: String,
    #[serde(default)]
    pub default_channels: Vec<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl ValidateRequest for TemplateRequest {
    fn validate_request(&self) -> AppResult<()> {
        if self.code.trim().is_empty() {
            return Err(AppError::Validation("模板编码不能为空".into()));
        }
        if self.code.chars().count() > 100 {
            return Err(AppError::Validation("模板编码不能超过 100 个字符".into()));
        }
        if self.name.trim().is_empty() {
            return Err(AppError::Validation("模板名称不能为空".into()));
        }
        if self.title_template.trim().is_empty() {
            return Err(AppError::Validation("标题模板不能为空".into()));
        }
        if self.content_template.trim().is_empty() {
            return Err(AppError::Validation("正文模板不能为空".into()));
        }
        for channel in &self.default_channels {
            if !matches!(channel.as_str(), "inapp" | "wecom" | "dingtalk" | "sms" | "miniapp") {
                return Err(AppError::Validation(format!("不支持的默认渠道：{channel}")));
            }
        }
        Ok(())
    }
}

/// 模板视图。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TemplateView {
    #[serde(with = "crate::shared::id_json")]
    pub id: i64,
    pub code: String,
    pub name: String,
    pub category: String,
    pub title_template: String,
    pub content_template: String,
    pub default_channels: Vec<String>,
    pub enabled: bool,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

/// 投递记录查询（`DeliveryQuery`）。
#[derive(Debug, Clone, Deserialize, IntoParams, ToSchema)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct DeliveryQuery {
    #[serde(default = "default_page")]
    pub page: u64,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
    /// 前端 DataTable 通用字段：投递记录默认分页返回，保留以兼容 wire。
    #[allow(dead_code)]
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub keyword: Option<String>,
    /// 前端 DataTable 通用过滤块：当前后端按显式字段过滤，保留以兼容 wire。
    #[allow(dead_code)]
    #[serde(default)]
    pub filters: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub created_at_start: Option<String>,
    #[serde(default)]
    pub created_at_end: Option<String>,
}

impl DeliveryQuery {
    pub fn page(&self) -> u64 {
        self.page.max(1)
    }
    pub fn page_size(&self) -> u64 {
        self.page_size.clamp(1, 1000)
    }
    pub fn keyword_trimmed(&self) -> Option<&str> {
        self.keyword
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
    pub fn status_trimmed(&self) -> Option<&str> {
        self.status
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
    pub fn channel_trimmed(&self) -> Option<&str> {
        self.channel
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
}

impl ValidateRequest for DeliveryQuery {}

/// 投递任务视图。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryView {
    #[serde(with = "crate::shared::id_json")]
    pub id: i64,
    #[serde(with = "crate::shared::id_json")]
    pub message_id: i64,
    #[serde(with = "crate::shared::id_json")]
    pub recipient_id: i64,
    pub channel: String,
    pub status: String,
    pub attempts: i32,
    pub next_retry_at: Option<chrono::NaiveDateTime>,
    pub last_error: String,
    pub provider_message_id: String,
    pub sent_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
    pub title: String,
}

/// 投递尝试日志视图。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryLogView {
    #[serde(with = "crate::shared::id_json")]
    pub id: i64,
    pub attempt_no: i32,
    pub status: String,
    pub http_status: Option<i32>,
    pub provider_message_id: String,
    pub error_code: String,
    pub error_message: String,
    pub duration_ms: i64,
    pub request_preview: String,
    pub response_preview: String,
    pub created_at: chrono::NaiveDateTime,
}

/// 重试结果。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RetryResult {
    #[serde(with = "crate::shared::id_json")]
    pub task_id: i64,
    pub status: String,
}

/// 通道连通性测试请求。
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TestChannelRequest {
    /// 可选的临时配置覆盖（前端表单未保存时直接测试）；为空则读取已保存的 message-push 配置。
    #[serde(default)]
    pub config: Option<Value>,
    /// 可选测试收件目标（手机号 / 邮箱 / userid）。
    #[serde(default)]
    pub recipient: Option<String>,
}

impl ValidateRequest for TestChannelRequest {}

/// 通道测试结果。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChannelTestResult {
    pub channel: String,
    pub success: bool,
    pub message: String,
    pub tested_at: chrono::NaiveDateTime,
}

/// WS 票据响应。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageTicketView {
    pub ticket: String,
    pub expires_in_seconds: u64,
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn message_list_query_accepts_camel_case_wire() {
        let query: MessageListQuery = serde_json::from_value(json!({
            "page": 1,
            "pageSize": 20,
            "readStatus": "unread",
            "createdAtStart": "2026-11-01T00:00:00",
            "createdAtEnd": "2026-11-30T23:59:59",
            "sortBy": "createdAt",
            "sortOrder": "desc",
            "keyword": "告警",
            "category": "alert"
        }))
        .unwrap();
        assert_eq!(query.page_size(), 20);
        assert_eq!(query.read_status(), Some("unread"));
        assert_eq!(
            query.created_at_start.as_deref(),
            Some("2026-11-01T00:00:00")
        );
        assert_eq!(query.created_at_end.as_deref(), Some("2026-11-30T23:59:59"));
        assert_eq!(query.sort_by.as_deref(), Some("createdAt"));
        assert_eq!(query.sort_order.as_deref(), Some("desc"));
        assert_eq!(query.keyword_trimmed(), Some("告警"));
        assert_eq!(query.category_trimmed(), Some("alert"));
    }

    #[test]
    fn delivery_query_accepts_camel_case_wire() {
        let query: DeliveryQuery = serde_json::from_value(json!({
            "pageSize": 50,
            "status": "retry",
            "channel": "sms",
            "createdAtStart": "2026-11-01",
            "createdAtEnd": "2026-11-30",
            "keyword": "任务"
        }))
        .unwrap();
        assert_eq!(query.page_size(), 50);
        assert_eq!(query.status_trimmed(), Some("retry"));
        assert_eq!(query.channel_trimmed(), Some("sms"));
        assert_eq!(query.created_at_start.as_deref(), Some("2026-11-01"));
        assert_eq!(query.created_at_end.as_deref(), Some("2026-11-30"));
    }

    #[test]
    fn recipient_selector_nested_object_accepts_camel_case() {
        let selector: RecipientSelector = serde_json::from_value(json!({
            "kind": "org",
            "ids": [1001, "1002"],
            "includeChildren": true
        }))
        .unwrap();
        assert_eq!(selector.kind(), "org");
        assert_eq!(selector.ids, vec![1001, 1002]);
        assert!(selector.include_children);

        let all: RecipientSelector = serde_json::from_value(json!({"kind": "all"})).unwrap();
        assert_eq!(all.kind(), "all");
        assert!(all.ids.is_empty());
        assert!(!all.include_children);
    }

    #[test]
    fn announcement_request_accepts_camel_case_wire() {
        let request: AnnouncementRequest = serde_json::from_value(json!({
            "title": "系统维护通知",
            "content": "今晚 22:00 维护",
            "level": "warning",
            "channels": ["inapp", "wecom"],
            "recipient": {"kind": "org", "ids": [7], "includeChildren": true},
            "expiresAt": "2026-12-01T00:00:00"
        }))
        .unwrap();
        assert_eq!(request.title, "系统维护通知");
        assert_eq!(request.level, "warning");
        assert_eq!(request.channels, vec!["inapp", "wecom"]);
        assert_eq!(request.recipient.kind(), "org");
        assert_eq!(request.recipient.ids, vec![7]);
        assert!(request.recipient.include_children);
        assert_eq!(request.expires_at.as_deref(), Some("2026-12-01T00:00:00"));
    }

    #[test]
    fn template_request_accepts_camel_case_wire() {
        let request: TemplateRequest = serde_json::from_value(json!({
            "code": "alert_default",
            "name": "默认告警模板",
            "category": "alert",
            "titleTemplate": "{level} 告警：{title}",
            "contentTemplate": "详情：{content}",
            "defaultChannels": ["inapp", "dingtalk"],
            "enabled": true
        }))
        .unwrap();
        assert_eq!(request.code, "alert_default");
        assert_eq!(request.title_template, "{level} 告警：{title}");
        assert_eq!(request.content_template, "详情：{content}");
        assert_eq!(request.default_channels, vec!["inapp", "dingtalk"]);
        assert_eq!(request.enabled, Some(true));
    }

    #[test]
    fn test_channel_and_read_all_requests_accept_camel_case() {
        let test: TestChannelRequest = serde_json::from_value(json!({
            "config": {"webhook": "https://example.com/hook"},
            "recipient": "13800000000"
        }))
        .unwrap();
        assert_eq!(test.recipient.as_deref(), Some("13800000000"));
        assert!(test.config.is_some());

        let read_all: ReadAllRequest = serde_json::from_value(json!({
            "createdAtStart": "2026-11-01T00:00:00",
            "createdAtEnd": "2026-11-30T23:59:59"
        }))
        .unwrap();
        assert_eq!(
            read_all.created_at_start.as_deref(),
            Some("2026-11-01T00:00:00")
        );
        assert_eq!(
            read_all.created_at_end.as_deref(),
            Some("2026-11-30T23:59:59")
        );
    }

    #[test]
    fn response_views_serialize_camel_case() {
        let ticket = MessageTicketView {
            ticket: "abc".to_string(),
            expires_in_seconds: 60,
        };
        let value = serde_json::to_value(ticket).unwrap();
        assert_eq!(value["ticket"], json!("abc"));
        assert_eq!(value["expiresInSeconds"], json!(60));

        let published = PublishResult {
            message_id: 9_007_199_254_740_993,
            recipient_count: 12,
            delivery_count: 3,
            created_at: chrono::NaiveDate::from_ymd_opt(2023, 11, 14)
                .unwrap()
                .and_hms_opt(22, 13, 20)
                .unwrap(),
        };
        let value = serde_json::to_value(published).unwrap();
        assert_eq!(value["messageId"], json!("9007199254740993"));
        assert_eq!(value["recipientCount"], json!(12));
        assert_eq!(value["deliveryCount"], json!(3));
        assert!(value.get("createdAt").is_some());
    }
}
