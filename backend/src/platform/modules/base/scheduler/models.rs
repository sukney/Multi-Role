use crate::shared::errors::AppResult;
use crate::shared::response::ValidateRequest;
use axboot_entity_meta::table_meta;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

pub mod scheduled_task {
    use super::*;

    #[table_meta(
        table_comment = "定时任务定义",
        label = "定时任务",
        scope = "platform",
        resource = "scheduled-tasks",
        keyword = ["name", "code", "description"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "scheduled_tasks", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "任务雪花 ID 主键", filter)]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(
            label = "编码",
            comment = "内置任务编码（对应后端注册表 key，唯一）",
            audit,
            max_length = 100,
            unique,
            example = "heartbeat",
            filter,
        )]
        pub code: String,
        #[column_meta(label = "任务名称", comment = "任务名称", audit, max_length = 100, example = "心跳任务", filter)]
        pub name: String,
        #[column_meta(label = "说明", comment = "任务说明", max_length = 255, default_value = "", filter)]
        pub description: String,
        #[column_meta(
            label = "Cron",
            comment = "cron 表达式（6 字段：秒 分 时 日 月 周）",
            max_length = 100,
            example = "0 * * * * *",
            filter,
        )]
        pub cron: String,
        #[column_meta(label = "是否启用", comment = "是否参与调度：停用后不再触发", default_value = "true", filter)]
        pub enabled: bool,
        #[column_meta(label = "最近执行", comment = "最近一次执行开始时间", filter)]
        pub last_run_at: Option<DateTime>,
        #[column_meta(label = "最近结果", comment = "最近一次执行结果：success / failed", max_length = 20, labels = "success=成功,failed=失败", filter)]
        pub last_status: Option<String>,
        #[column_meta(comment = "创建时间", filter)]
        #[sea_orm(default_value = "now()")]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间")]
        #[sea_orm(default_value = "now()")]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod scheduled_task_log {
    use super::*;

    #[table_meta(
        table_comment = "定时任务执行日志",
        label = "任务日志",
        scope = "platform",
        resource = "scheduled-task-logs",
        partition_by = "started_at",
        partition_strategy = "range_day",
        partition_retention_days = 30,
        indexes = [
            index(
                name = "idx_task_logs_task_started",
                columns = [("task_id", "asc"), ("started_at", "desc")]
            )
        ],
        keyword = ["task_code"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "scheduled_task_logs", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "日志雪花 ID 主键", filter)]
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        #[column_meta(comment = "关联任务 ID", filter)]
        pub task_id: i64,
        #[column_meta(comment = "任务编码（冗余，便于筛选）", max_length = 100, filter)]
        pub task_code: String,
        #[column_meta(comment = "执行结果：success / failed", max_length = 20, filter)]
        pub status: String,
        #[column_meta(comment = "执行开始时间", filter)]
        pub started_at: DateTime,
        #[column_meta(comment = "执行结束时间", filter)]
        pub finished_at: Option<DateTime>,
        #[column_meta(comment = "耗时（毫秒）", default_value = "0", filter)]
        pub duration_ms: i64,
        #[column_meta(comment = "成功输出或错误信息", default_value = "")]
        pub message: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "scheduled-tasks")]
#[derive(Debug, Serialize, ToSchema)]
/// 定时任务视图
pub struct TaskResponse {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub code: String,
    pub name: String,
    pub description: String,
    pub cron: String,
    pub enabled: bool,
    pub last_run_at: Option<chrono::NaiveDateTime>,
    pub last_status: Option<String>,
    pub next_run: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

impl From<scheduled_task::Model> for TaskResponse {
    fn from(model: scheduled_task::Model) -> Self {
        Self {
            id: model.id,
            code: model.code,
            name: model.name,
            description: model.description,
            next_run: crate::shared::scheduler::next_run_str(&model.cron),
            cron: model.cron,
            enabled: model.enabled,
            last_run_at: model.last_run_at,
            last_status: model.last_status,
            created_at: model.created_at,
            updated_at: model.updated_at,
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "scheduled-task-logs")]
#[derive(Debug, Serialize, ToSchema)]
/// 定时任务执行日志视图
pub struct LogResponse {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub task_code: String,
    pub status: String,
    pub started_at: chrono::NaiveDateTime,
    pub finished_at: Option<chrono::NaiveDateTime>,
    pub duration_ms: i64,
    pub message: String,
}

impl From<scheduled_task_log::Model> for LogResponse {
    fn from(model: scheduled_task_log::Model) -> Self {
        Self {
            id: model.id,
            task_code: model.task_code,
            status: model.status,
            started_at: model.started_at,
            finished_at: model.finished_at,
            duration_ms: model.duration_ms,
            message: model.message,
        }
    }
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "scheduled-tasks")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
/// 编辑 cron 请求体
pub struct UpdateCronRequest {
    /// cron 表达式
    #[schema(
        required = true,
        min_length = 1,
        max_length = 100,
        example = "0 */5 * * * *"
    )]
    pub cron: String,
}

impl ValidateRequest for UpdateCronRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        crate::shared::scheduler::validate_cron(self.cron.trim())
    }
}

/// 任务日志查询参数；显式声明通用分页字段，避免 serde_urlencoded 的 flatten 类型问题。
#[derive(Debug, Deserialize, IntoParams, ToSchema, axboot_api_macro::ValidateRequest)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct LogQuery {
    #[serde(default = "default_page")]
    /// 页码，从 1 开始。
    pub page: u64,
    #[serde(default = "default_page_size")]
    /// 每页条数。
    pub page_size: u64,
    #[serde(default)]
    /// 显式请求全量数据。
    pub all: bool,
    #[serde(default)]
    /// 排序字段。
    #[param(max_length = 100)]
    pub sort_by: Option<String>,
    #[serde(default)]
    /// 排序方向：asc 或 desc。
    #[param(max_length = 4)]
    pub sort_order: Option<String>,
    #[serde(default)]
    /// JSON 格式的动态过滤条件。
    #[param(max_length = 65536)]
    pub filters: Option<String>,
    #[serde(default)]
    /// 关键字模糊查询。
    #[param(max_length = 200)]
    pub keyword: Option<String>,
    #[serde(default)]
    /// 开始时间下界（含）。
    #[param(max_length = 64)]
    pub start_from: Option<String>,
    #[serde(default)]
    /// 开始时间上界（含）。
    #[param(max_length = 64)]
    pub start_to: Option<String>,
}

fn default_page() -> u64 {
    1
}

fn default_page_size() -> u64 {
    20
}

impl LogQuery {
    pub fn to_page_query(&self) -> crate::shared::query::PageQuery {
        crate::shared::query::PageQuery {
            page: self.page,
            page_size: self.page_size,
            all: self.all,
            sort_by: self.sort_by.clone(),
            sort_order: self.sort_order.clone(),
            filters: self.filters.clone(),
            keyword: self.keyword.clone(),
        }
    }
}

pub fn parse_log_date(
    value: &Option<String>,
    end_exclusive: bool,
) -> Option<chrono::NaiveDateTime> {
    let value = value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let value = serde_json::Value::String(value.to_string());
    if end_exclusive {
        match crate::shared::query::parse_date_range_end_exclusive(&value) {
            Ok(sea_orm::Value::ChronoDateTime(Some(value))) => Some(value),
            _ => None,
        }
    } else {
        crate::shared::query::parse_datetime(&value, false).ok()
    }
}
