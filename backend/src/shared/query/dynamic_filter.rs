//! 解析前端 `DataTable.vue` 生成的 DynamicFilterInfo（FreeSql 风格）。
//!
//! 结构（可递归嵌套分组）：
//! `{ "Logic": "And"|"Or", "Filters": [ { "Field", "Operator", "Value" } ], "Groups": [ <同结构> ] }`
//! 本节点的 `Logic` 同时作用于 `Filters`（叶子）与 `Groups`（子分组），
//! 从而支持 `WHERE (a AND b) OR (d AND e)` 这类任意层级分组。

use serde::Deserialize;
use utoipa::ToSchema;

/// 条件之间的关系
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
pub enum FilterLogic {
    /// 所有叶子条件和子分组必须同时满足（AND）。
    And,
    /// 任一叶子条件或子分组满足即可（OR）。
    Or,
}

/// 单个过滤叶子条件
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "PascalCase")]
pub struct FilterLeaf {
    /// 字段名，必须在当前接口的字段白名单内，例如 name、created_at。
    pub field: String,
    /// 操作符，例如 Equal、Contains、DateRange、Any。
    pub operator: String,
    /// 过滤值；范围操作符传二元数组，Any/NotAny 传数组或逗号分隔字符串。
    #[serde(default)]
    pub value: serde_json::Value,
}

/// 顶层过滤描述（可递归嵌套子分组）
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "PascalCase")]
pub struct DynamicFilterInfo {
    /// 本层叶子条件与子分组之间的逻辑关系，默认 And。
    #[serde(default = "default_logic")]
    pub logic: FilterLogic,
    /// 当前层的叶子过滤条件。
    #[serde(default)]
    pub filters: Vec<FilterLeaf>,
    /// 子分组，递归结构；本节点 `logic` 同时作用于 `filters` 与 `groups`。
    #[serde(default)]
    pub groups: Vec<DynamicFilterInfo>,
}

fn default_logic() -> FilterLogic {
    FilterLogic::And
}

/// 支持的操作符（与前端 OPERATOR_LABELS / OPERATOR_GROUPS 对齐）
pub mod operators {
    pub const EQUAL: &str = "Equal";
    pub const NOT_EQUAL: &str = "NotEqual";
    pub const CONTAINS: &str = "Contains";
    pub const NOT_CONTAINS: &str = "NotContains";
    pub const STARTS_WITH: &str = "StartsWith";
    pub const ENDS_WITH: &str = "EndsWith";
    pub const GREATER_THAN: &str = "GreaterThan";
    pub const GREATER_THAN_OR_EQUAL: &str = "GreaterThanOrEqual";
    pub const LESS_THAN: &str = "LessThan";
    pub const LESS_THAN_OR_EQUAL: &str = "LessThanOrEqual";
    pub const RANGE: &str = "Range";
    pub const DATE_RANGE: &str = "DateRange";
    pub const ANY: &str = "Any";
    pub const NOT_ANY: &str = "NotAny";
}
