use axboot_entity_meta::table_meta;
use sea_orm::entity::prelude::*;
use serde::Serialize;
use utoipa::ToSchema;

pub mod platform_login_log {
    use super::*;

    #[table_meta(
        table_comment = "平台登录日志",
        label = "登录日志",
        scope = "platform",
        resource = "login-logs",
        partition_by = "created_at",
        partition_strategy = "range_day",
        partition_retention_days = 30,
        indexes = [
            index(name = "idx_plogin_created", columns = [("created_at", "desc")]),
            index(name = "idx_plogin_account", columns = [("account", "asc")])
        ],
        keyword = ["account"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "platform_login_logs", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "日志雪花 ID 主键", primary_key, filter)]
        pub id: i64,
        #[column_meta(comment = "登录账号", max_length = 100, filter)]
        pub account: String,
        #[column_meta(comment = "登录结果：success / failed", max_length = 20, labels = "success=成功,failed=失败", filter)]
        pub status: String,
        #[column_meta(label = "说明", comment = "结果说明 / 失败原因", default_value = "", filter)]
        pub message: String,
        #[column_meta(comment = "客户端 IP", max_length = 100, default_value = "", filter)]
        pub ip: String,
        #[column_meta(comment = "原始 User-Agent", default_value = "", grid_hidden)]
        pub user_agent: String,
        #[column_meta(comment = "浏览器", max_length = 100, default_value = "", filter)]
        pub browser: String,
        #[column_meta(comment = "操作系统", max_length = 100, default_value = "", filter)]
        pub os: String,
        #[column_meta(label = "耗时(ms)", comment = "耗时（毫秒）", default_value = "0", filter)]
        pub duration_ms: i64,
        #[column_meta(comment = "创建时间", filter)]
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod platform_operation_log {
    use super::*;

    #[table_meta(
        table_comment = "平台操作日志",
        label = "操作日志",
        scope = "platform",
        resource = "operation-logs",
        partition_by = "created_at",
        partition_strategy = "range_day",
        partition_retention_days = 30,
        indexes = [
            index(name = "idx_poperation_created", columns = [("created_at", "desc")]),
            index(name = "idx_poperation_account", columns = [("account", "asc")])
        ],
        keyword = ["account", "path"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "platform_operation_logs", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "日志雪花 ID 主键", primary_key, filter)]
        pub id: i64,
        #[column_meta(comment = "操作账号", max_length = 100, default_value = "", filter)]
        pub account: String,
        #[column_meta(comment = "HTTP 方法", max_length = 10, filter)]
        pub method: String,
        #[column_meta(comment = "请求路径", max_length = 255, filter)]
        pub path: String,
        #[column_meta(comment = "查询串", default_value = "", grid_hidden)]
        pub query: String,
        #[column_meta(comment = "请求体（截断）", default_value = "")]
        pub request_body: String,
        #[column_meta(comment = "响应状态码", default_value = "0", filter)]
        pub response_status: i32,
        #[column_meta(comment = "响应体（截断）", default_value = "")]
        pub response_body: String,
        #[column_meta(label = "耗时(ms)", comment = "耗时（毫秒）", default_value = "0", filter)]
        pub duration_ms: i64,
        #[column_meta(comment = "客户端 IP", max_length = 100, default_value = "", filter)]
        pub ip: String,
        #[column_meta(comment = "原始 User-Agent", default_value = "", grid_hidden)]
        pub user_agent: String,
        #[column_meta(comment = "浏览器", max_length = 100, default_value = "", filter)]
        pub browser: String,
        #[column_meta(comment = "操作系统", max_length = 100, default_value = "", filter)]
        pub os: String,
        #[column_meta(comment = "创建时间", filter)]
        pub created_at: DateTime,
        #[column_meta(comment = "接口描述", default_value = "", filter)]
        pub description: String,
        #[column_meta(comment = "结构化操作摘要", default_value = "", filter)]
        pub summary: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod platform_error_log {
    use super::*;

    #[table_meta(
        table_comment = "平台系统错误日志",
        label = "错误日志",
        scope = "platform",
        resource = "error-logs",
        partition_by = "created_at",
        partition_strategy = "range_day",
        partition_retention_days = 30,
        indexes = [
            index(name = "idx_perror_created", columns = [("created_at", "desc")]),
            index(name = "idx_perror_path", columns = [("path", "asc")])
        ],
        keyword = ["message", "path"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "platform_error_logs", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "日志雪花 ID 主键", primary_key, filter)]
        pub id: i64,
        #[column_meta(comment = "日志级别", max_length = 20, default_value = "error", filter)]
        pub level: String,
        #[column_meta(comment = "HTTP 方法", max_length = 10, default_value = "", filter)]
        pub method: String,
        #[column_meta(comment = "请求路径", max_length = 255, default_value = "", filter)]
        pub path: String,
        #[column_meta(comment = "响应状态码", default_value = "0", filter)]
        pub status: i32,
        #[column_meta(comment = "错误摘要", default_value = "", filter)]
        pub message: String,
        #[column_meta(label = "异常详情", comment = "内部异常 / 堆栈 / 响应体", default_value = "")]
        pub detail: String,
        #[column_meta(comment = "客户端 IP", max_length = 100, default_value = "", filter)]
        pub ip: String,
        #[column_meta(comment = "创建时间", filter)]
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "login-logs")]
#[derive(Debug, Serialize, ToSchema)]
/// 平台登录日志视图
pub struct LoginLogResponse {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub account: String,
    pub status: String,
    pub message: String,
    pub ip: String,
    pub user_agent: String,
    pub browser: String,
    pub os: String,
    pub duration_ms: i64,
    pub created_at: chrono::NaiveDateTime,
}

impl From<platform_login_log::Model> for LoginLogResponse {
    fn from(model: platform_login_log::Model) -> Self {
        Self {
            id: model.id,
            account: model.account,
            status: model.status,
            message: model.message,
            ip: model.ip,
            user_agent: model.user_agent,
            browser: model.browser,
            os: model.os,
            duration_ms: model.duration_ms,
            created_at: model.created_at,
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "operation-logs")]
#[derive(Debug, Serialize, ToSchema)]
/// 平台操作日志视图
pub struct OperationLogResponse {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub account: String,
    pub method: String,
    pub path: String,
    pub query: String,
    pub request_body: String,
    pub response_status: i32,
    pub response_body: String,
    pub duration_ms: i64,
    pub ip: String,
    pub user_agent: String,
    pub browser: String,
    pub os: String,
    pub created_at: chrono::NaiveDateTime,
    pub description: String,
    pub summary: String,
}

impl From<platform_operation_log::Model> for OperationLogResponse {
    fn from(model: platform_operation_log::Model) -> Self {
        Self {
            id: model.id,
            account: model.account,
            method: model.method,
            path: model.path,
            query: model.query,
            request_body: model.request_body,
            response_status: model.response_status,
            response_body: model.response_body,
            duration_ms: model.duration_ms,
            ip: model.ip,
            user_agent: model.user_agent,
            browser: model.browser,
            os: model.os,
            created_at: model.created_at,
            description: model.description,
            summary: model.summary,
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "error-logs")]
#[derive(Debug, Serialize, ToSchema)]
/// 平台系统错误日志视图
pub struct ErrorLogResponse {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub level: String,
    pub method: String,
    pub path: String,
    pub status: i32,
    pub message: String,
    pub detail: String,
    pub ip: String,
    pub created_at: chrono::NaiveDateTime,
}

impl From<platform_error_log::Model> for ErrorLogResponse {
    fn from(model: platform_error_log::Model) -> Self {
        Self {
            id: model.id,
            level: model.level,
            method: model.method,
            path: model.path,
            status: model.status,
            message: model.message,
            detail: model.detail,
            ip: model.ip,
            created_at: model.created_at,
        }
    }
}
