//! 表格导入 / 导出公共层（元数据驱动）。
//!
//! 设计目标：业务模块只写 3 个 handler，列清单、表头、必填、长度、枚举、
//! 唯一冲突目标、外键解析全部从 `#[table_meta]` 生成的运行时元数据推导。
//!
//! 分层：
//! - [`spec`] 把 `TableMeta` + `CHECKS` + `INDEXES` + `FOREIGN_KEYS` 合成 [`GridSpec`]
//! - [`export`] 分批取数（每批 1000 行）流式写 CSV，不在内存里攒全表
//! - [`import`] CSV / xlsx 两套解析 + dryRun 校验 + 事务写入 + 冲突策略
//! - [`template`] 生成带数据验证下拉的 xlsx 模板（关系列约束到隐藏关系表）
//! - [`relation`] 外键表按 `code / name → id` 预加载，导入不走 N+1
//!
//! 枚举中文标签不在这里维护：由实体用 `#[column_meta(labels = ...)]` 就地声明。

pub mod export;
pub mod import;
pub mod relation;
pub mod spec;
pub mod template;

pub use export::export_csv;
pub use export::export_rendered;
pub use import::import as import_rows;
pub use template::template_xlsx;

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

/// 由 `#[table_meta]` 生成的列名映射能力（模块无需手写）。
pub trait GridEntity: sea_orm::EntityTrait {
    /// 表名（来自 `#[sea_orm(table_name = "...")]`）。
    fn table_name() -> &'static str;
    /// 列名 → Column 变体。
    fn column_of(name: &str) -> Option<Self::Column>;
}

/// 单元格语义类型，决定导出渲染与导入取值方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Text,
    Int,
    Bool,
    DateTime,
    Json,
}

impl CellKind {
    pub fn from_rust_type(rust_type: &str) -> Self {
        match rust_type {
            "bool" => Self::Bool,
            "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" => Self::Int,
            "Json" | "JsonValue" => Self::Json,
            other if other.contains("DateTime") => Self::DateTime,
            _ => Self::Text,
        }
    }

    /// INSERT 里用的 PostgreSQL 目标类型（先转文本再 CAST，避免类型编码不匹配）。
    pub fn pg_cast(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Int => "bigint",
            Self::Bool => "boolean",
            Self::DateTime => "timestamptz",
            Self::Json => "jsonb",
        }
    }
}

/// 单列的表格语义。
#[derive(Clone, Debug)]
pub struct GridColumn {
    pub name: &'static str,
    pub header: String,
    pub kind: CellKind,
    pub export: bool,
    pub import: bool,
    pub required: bool,
    pub max_length: Option<usize>,
    /// 最小长度（元数据保留，供前端与后续校验使用）。
    #[allow(dead_code)]
    pub min_length: Option<usize>,
    pub default_value: Option<&'static str>,
    /// 枚举 (code, 中文标签)。
    pub enum_options: Vec<(String, String)>,
    /// 外键目标表（`code / name → id` 解析用）；None 表示不是外键列。
    pub fk_table: Option<String>,
    /// 整数列的缩放位数：导出时按 `10^-scale` 输出小数（金额「分 → 元」用）。
    pub scale: Option<u16>,
    /// 整数列的 0 值语义：导出渲染成「不限」（授信额度 0 = 不限额）。
    pub zero_unlimited: bool,
    /// 时间列存的是本地墙钟（非 UTC）：导出原样输出，不做时区换算。
    pub naive_local: bool,
}

/// 归属作用域：公共层只认识「归属列 + 当前值」，不关心业务上叫什么。
///
/// 列名由实体的 `#[column_meta(scope)]` 声明，公共层不知道业务含义。
#[derive(Clone, Copy, Debug)]
pub struct GridScope {
    pub column: &'static str,
    pub value: i64,
}

/// 一张表在表格里的完整投影。
#[derive(Clone, Debug)]
pub struct GridSpec {
    pub table: &'static str,
    pub label: String,
    /// 归属列名（实体用 `#[column_meta(scope)]` 标记）；无归属列的表为 None。
    pub scope_column: Option<&'static str>,
    pub columns: Vec<GridColumn>,
    /// 唯一索引列（导入冲突目标）；取第一组全部包含在插入列的索引。
    pub unique_sets: Vec<Vec<&'static str>>,
    /// 是否有自引用父列（`parent_id`），导入需要两轮。
    pub has_parent: bool,
    /// 自动生成的外部 ID 列（`external_id`）。
    pub has_external_id: bool,
}

impl GridSpec {
    pub fn export_columns(&self) -> impl Iterator<Item = &GridColumn> {
        self.columns.iter().filter(|column| column.export)
    }

    pub fn import_columns(&self) -> impl Iterator<Item = &GridColumn> {
        self.columns.iter().filter(|column| column.import)
    }

    pub fn column(&self, name: &str) -> Option<&GridColumn> {
        self.columns.iter().find(|column| column.name == name)
    }
}

/// 导出请求参数（与列表接口的过滤 / 排序参数保持一致）。
#[derive(Debug, Clone, Default, Deserialize, IntoParams, ToSchema)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// 关键字模糊查询
    pub keyword: Option<String>,
    /// 排序字段（列 prop）
    pub sort_by: Option<String>,
    /// 排序方向 asc / desc
    pub sort_order: Option<String>,
    /// DynamicFilterInfo JSON 字符串
    pub filters: Option<String>,
    /// 只导出这些列（逗号分隔的列 prop）
    pub columns: Option<String>,
    /// IANA 时区名，如 `Asia/Shanghai`；缺省按调用方给的默认时区 → 平台默认
    pub tz: Option<String>,
}

impl ExportQuery {
    /// 转成列表接口同款分页参数（导出固定全量 + 单页上限）。
    pub fn as_page_query(&self) -> crate::shared::query::PageQuery {
        crate::shared::query::PageQuery {
            page: 1,
            page_size: 1000,
            all: true,
            sort_by: self.sort_by.clone(),
            sort_order: self.sort_order.clone(),
            filters: self.filters.clone(),
            keyword: self.keyword.clone(),
        }
    }
}

/// 导入请求参数。
#[derive(Debug, Clone, Default, Deserialize, IntoParams, ToSchema)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// true = 只校验不写库
    pub dry_run: Option<bool>,
}

/// 一行导入错误。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportError {
    /// 数据行号（与 Excel 行号一致，从 1 开始，表头算第 1 行）
    pub row: u64,
    /// 出错的列（中文表头）
    pub column: String,
    pub message: String,
}

/// 导入 / 校验结果。
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct ImportReport {
    pub dry_run: bool,
    pub total: u64,
    pub valid: u64,
    pub inserted: u64,
    pub updated: u64,
    pub skipped: u64,
    pub failed: u64,
    pub errors: Vec<ImportError>,
    pub warnings: Vec<String>,
}

/// 导出错误统一文案。
pub fn export_limit_error(limit: u64) -> crate::shared::errors::AppError {
    crate::shared::errors::AppError::Validation(format!(
        "导出数据量超出上限（{limit} 行），请缩小时间范围或加筛选条件"
    ))
}


impl crate::shared::response::ValidateRequest for ExportQuery {}

impl crate::shared::response::ValidateRequest for ImportQuery {}
