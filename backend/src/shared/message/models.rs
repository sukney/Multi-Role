//! 消息中心 5 张表实体（单 schema `public`，平台端实现）。
//!
//! - `messages` / `message_recipients` 按 `created_at` 日分区，数据库主键复合 `(id, created_at)`；
//!   实体侧仍以雪花 `id` 作为 SeaORM 主键，建表时由 `table_schema` 自动把分区键并入主键。
//! - `message_delivery_tasks` / `message_delivery_logs` / `message_templates` 为普通表。
//! - 收件人 `user_id` 逻辑指向 `public.platform_users.id`，不建数据库外键（与仓库既有约定一致）。

use axboot_entity_meta::table_meta;
use sea_orm::entity::prelude::*;

/// 消息主表（公告 / 系统消息 / 待办）。
pub mod message {
    use super::*;

    #[table_meta(
        table_comment = "消息主表",
        label = "消息",
        scope = "platform",
        resource = "messages",
        partition_by = "created_at",
        partition_strategy = "range_day",
        indexes = [
            index(name = "idx_messages_status_published", columns = [("status", "asc"), ("published_at", "desc")]),
            index(name = "idx_messages_created", columns = [("created_at", "desc")]),
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "messages", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "消息雪花 ID 主键")]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(
            comment = "消息分类：announcement/system/todo 等",
            max_length = 30,
            default_value = "system"
        )]
        pub category: String,
        #[column_meta(
            comment = "级别：info/warning/critical",
            max_length = 20,
            default_value = "info"
        )]
        pub level: String,
        #[column_meta(comment = "标题（模板渲染后）", max_length = 200)]
        pub title: String,
        #[column_meta(comment = "正文（模板渲染后）")]
        #[sea_orm(column_type = "Text")]
        pub content: String,
        #[column_meta(
            comment = "来源类型：system/manual/biz",
            max_length = 30,
            default_value = "manual"
        )]
        pub source_type: String,
        #[column_meta(comment = "来源标识", max_length = 100, default_value = "")]
        pub source_code: String,
        #[column_meta(comment = "业务类型", max_length = 50, default_value = "")]
        pub biz_type: String,
        #[column_meta(comment = "业务 ID", max_length = 100, default_value = "")]
        pub biz_id: String,
        #[column_meta(comment = "点击跳转地址", max_length = 500, default_value = "")]
        pub jump_url: String,
        #[column_meta(comment = "发送人平台用户 ID")]
        #[serde(with = "crate::shared::id_json::optional")]
        pub sender_id: Option<i64>,
        #[column_meta(comment = "发送人展示名", max_length = 50, default_value = "")]
        pub sender_name: String,
        #[column_meta(
            comment = "状态：published/revoked",
            max_length = 20,
            default_value = "published"
        )]
        pub status: String,
        #[column_meta(comment = "发布时间")]
        pub published_at: Option<DateTime>,
        #[column_meta(comment = "过期时间（NULL 表示不过期）")]
        pub expires_at: Option<DateTime>,
        #[column_meta(comment = "创建时间（分区键）", default_value = "now()")]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间", default_value = "now()")]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

/// 消息收件人明细（站内信收件箱）。
pub mod message_recipient {
    use super::*;

    #[table_meta(
        table_comment = "消息收件人明细",
        label = "消息收件人",
        scope = "platform",
        resource = "message-recipients",
        partition_by = "created_at",
        partition_strategy = "range_day",
        indexes = [
            index(name = "idx_msg_recip_message", columns = [("message_id", "asc"), ("created_at", "desc")]),
            index(name = "idx_msg_recip_user", columns = [("user_id", "asc"), ("read_at", "asc")]),
            index(name = "idx_msg_recip_user_msg", columns = [("user_id", "asc"), ("message_id", "asc")]),
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "message_recipients", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "收件记录雪花 ID 主键")]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(comment = "消息 ID")]
        #[serde(with = "crate::shared::id_json")]
        pub message_id: i64,
        #[column_meta(comment = "父表分区键冗余，join 用")]
        pub message_created_at: DateTime,
        #[column_meta(comment = "收件人平台用户 ID（platform_users.id）")]
        #[serde(with = "crate::shared::id_json")]
        pub user_id: i64,
        #[column_meta(comment = "收件人姓名快照", max_length = 50, default_value = "")]
        pub user_name: String,
        #[column_meta(comment = "收件人用户名快照", max_length = 50, default_value = "")]
        pub username: String,
        #[column_meta(comment = "收件人手机号快照", max_length = 20, default_value = "")]
        pub phone: String,
        #[column_meta(comment = "收件人邮箱快照", max_length = 255, default_value = "")]
        pub email: String,
        #[column_meta(comment = "企业微信 userid 快照", max_length = 100, default_value = "")]
        pub wecom_userid: String,
        #[column_meta(comment = "钉钉 userid 快照", max_length = 100, default_value = "")]
        pub dingtalk_userid: String,
        #[column_meta(comment = "微信小程序 openid 快照（订阅消息定向推送）", max_length = 64, default_value = "")]
        pub miniapp_openid: String,
        #[column_meta(
            comment = "收件人主体类型：platform=平台后台用户",
            max_length = 20,
            default_value = "platform"
        )]
        pub recipient_type: String,
        #[column_meta(comment = "已读时间")]
        pub read_at: Option<DateTime>,
        #[column_meta(comment = "撤回时间")]
        pub revoked_at: Option<DateTime>,
        #[column_meta(comment = "用户隐藏时间")]
        pub hidden_at: Option<DateTime>,
        #[column_meta(comment = "创建时间（分区键）", default_value = "now()")]
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

/// 多渠道投递任务（含租约与指数退避重试）。
pub mod message_delivery_task {
    use super::*;

    #[table_meta(
        table_comment = "消息投递任务",
        label = "消息投递任务",
        scope = "platform",
        resource = "message-delivery-tasks",
        indexes = [
            index(name = "idx_msg_tasks_status_next", columns = [("status", "asc"), ("next_retry_at", "asc")]),
            index(name = "idx_msg_tasks_message", columns = [("message_id", "asc")]),
            index(name = "idx_msg_tasks_recipient", columns = [("recipient_id", "asc")]),
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "message_delivery_tasks", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "投递任务雪花 ID 主键")]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(comment = "消息 ID")]
        #[serde(with = "crate::shared::id_json")]
        pub message_id: i64,
        #[column_meta(comment = "消息创建时间冗余")]
        pub message_created_at: DateTime,
        #[column_meta(comment = "收件人明细 ID")]
        #[serde(with = "crate::shared::id_json")]
        pub recipient_id: i64,
        #[column_meta(comment = "消息标题快照", max_length = 200, default_value = "")]
        pub message_title: String,
        #[column_meta(comment = "投递渠道：wecom/dingtalk/sms/miniapp", max_length = 20)]
        pub channel: String,
        #[column_meta(
            comment = "配置版本（crypto::version）",
            max_length = 64,
            default_value = ""
        )]
        pub config_version: String,
        #[column_meta(comment = "渠道配置密文快照（JSON 字符串）")]
        pub config_snapshot: Option<Json>,
        #[column_meta(comment = "模板变量 JSON")]
        pub variables: Json,
        #[column_meta(
            comment = "状态：pending/sending/retry/success/failed/skipped",
            max_length = 20,
            default_value = "pending"
        )]
        pub status: String,
        #[column_meta(comment = "已尝试次数", default_value = "0")]
        pub attempts: i32,
        #[column_meta(comment = "下次可重试时间")]
        pub next_retry_at: Option<DateTime>,
        #[column_meta(comment = "租约到期时间（抢占锁）")]
        pub leased_until: Option<DateTime>,
        #[column_meta(comment = "最近一次错误信息")]
        #[sea_orm(column_type = "Text")]
        pub last_error: Option<String>,
        #[column_meta(comment = "渠道侧消息 ID", max_length = 200, default_value = "")]
        pub provider_message_id: String,
        #[column_meta(comment = "发送成功时间")]
        pub sent_at: Option<DateTime>,
        #[column_meta(comment = "创建时间", default_value = "now()")]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间", default_value = "now()")]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

/// 每次投递尝试的日志。
pub mod message_delivery_log {
    use super::*;

    #[table_meta(
        table_comment = "消息投递日志",
        label = "消息投递日志",
        scope = "platform",
        resource = "message-delivery-logs",
        indexes = [
            index(name = "idx_msg_logs_task", columns = [("task_id", "asc")]),
            index(name = "idx_msg_logs_message", columns = [("message_id", "asc")]),
            index(name = "idx_msg_logs_created", columns = [("created_at", "desc")]),
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "message_delivery_logs", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "日志雪花 ID 主键")]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(comment = "投递任务 ID")]
        #[serde(with = "crate::shared::id_json::optional")]
        pub task_id: Option<i64>,
        #[column_meta(comment = "任务创建时间冗余")]
        pub task_created_at: Option<DateTime>,
        #[column_meta(comment = "消息 ID")]
        #[serde(with = "crate::shared::id_json::optional")]
        pub message_id: Option<i64>,
        #[column_meta(comment = "投递渠道", max_length = 20, default_value = "")]
        pub channel: String,
        #[column_meta(comment = "第几次尝试", default_value = "1")]
        pub attempt_no: i32,
        #[column_meta(
            comment = "本次结果：success/failed",
            max_length = 20,
            default_value = ""
        )]
        pub status: String,
        #[column_meta(comment = "HTTP 状态码")]
        pub http_status: Option<i32>,
        #[column_meta(comment = "渠道侧消息 ID", max_length = 200, default_value = "")]
        pub provider_message_id: String,
        #[column_meta(comment = "渠道错误码", max_length = 100, default_value = "")]
        pub error_code: String,
        #[column_meta(comment = "错误信息")]
        #[sea_orm(column_type = "Text")]
        pub error_message: String,
        #[column_meta(comment = "耗时毫秒", default_value = "0")]
        pub duration_ms: i64,
        #[column_meta(comment = "请求预览（脱敏截断）")]
        #[sea_orm(column_type = "Text")]
        pub request_preview: String,
        #[column_meta(comment = "响应预览（脱敏截断）")]
        #[sea_orm(column_type = "Text")]
        pub response_preview: String,
        #[column_meta(comment = "创建时间", default_value = "now()")]
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

/// 消息模板（code 全局唯一）。
pub mod message_template {
    use super::*;

    #[table_meta(
        table_comment = "消息模板",
        label = "消息模板",
        scope = "platform",
        resource = "message-templates",
        keyword = ["name", "code"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "message_templates", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "模板雪花 ID 主键", filter)]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(comment = "模板编码（全局唯一）", max_length = 100, unique, filter)]
        pub code: String,
        #[column_meta(comment = "模板名称", max_length = 100, filter)]
        pub name: String,
        #[column_meta(comment = "模板分类", max_length = 50, default_value = "", filter)]
        pub category: String,
        #[column_meta(comment = "标题模板（{变量} 占位符）", max_length = 200)]
        pub title_template: String,
        #[column_meta(comment = "正文模板（{变量} 占位符）")]
        #[sea_orm(column_type = "Text")]
        pub content_template: String,
        #[column_meta(label = "默认渠道", comment = "默认投递渠道 JSON 数组", default_value = "[]")]
        pub default_channels: Json,
        #[column_meta(comment = "是否启用", default_value = "true", filter)]
        pub enabled: bool,
        #[column_meta(comment = "创建时间", default_value = "now()", filter)]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间", default_value = "now()", filter)]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}
