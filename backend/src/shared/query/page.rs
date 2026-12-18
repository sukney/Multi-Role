//! 通用分页 / 动态过滤的请求参数与响应类型。
//!
//! 与前端 `DataTable.vue` 的 `queryArgs()` 输出对齐：
//! - 请求：`{ page, pageSize, sortBy, sortOrder, filters }`（camelCase）
//! - `filters` 为 DynamicFilterInfo 的 JSON 字符串，见 [`super::dynamic_filter`]
//! - 响应：`{ items, total }`，前端 `DataTable.normalize` 可直接识别

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

fn default_page() -> u64 {
    1
}
fn default_page_size() -> u64 {
    20
}

/// 列表查询统一入参。作为 Axum `Query<PageQuery>` 使用。
#[derive(
    Debug, Clone, Deserialize, IntoParams, ToSchema, axboot_api_macro::ValidateRequest,
)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// 页码，从 1 开始；默认 1。
    #[serde(default = "default_page")]
    #[param(example = 1)]
    pub page: u64,
    /// 每页条数，服务端会 clamp 到 [1, 1000]
    #[serde(default = "default_page_size")]
    #[param(example = 20)]
    pub page_size: u64,
    /// 显式请求全量数据（导出、树形列表等）；默认仍按分页返回。
    #[serde(default)]
    #[param(example = false)]
    pub all: bool,
    /// 排序字段（前端列 prop，需在实体白名单内）
    #[serde(default)]
    #[param(max_length = 100, example = "created_at")]
    pub sort_by: Option<String>,
    /// 排序方向："asc" / "desc"
    #[serde(default)]
    #[param(max_length = 4, example = "desc")]
    pub sort_order: Option<String>,
    /// DynamicFilterInfo 的 JSON 字符串；空串 / null 视为无过滤
    #[serde(default)]
    #[param(value_type = String, max_length = 65536, example = r#"{"Logic":"And","Filters":[{"Field":"name","Operator":"Contains","Value":"acme"}],"Groups":[]}"#)]
    pub filters: Option<String>,
    /// 关键字模糊查询：对实体声明的 keyword 列（一般名称 / 编码）做 OR contains
    #[serde(default)]
    #[param(max_length = 200, example = "acme")]
    pub keyword: Option<String>,
}

impl PageQuery {
    /// 归一化后的页码（>=1）
    pub fn page(&self) -> u64 {
        self.page.max(1)
    }

    /// 归一化后的每页条数（[1, 1000]）
    pub fn page_size(&self) -> u64 {
        self.clamp_page_size(self.page_size)
    }

    fn clamp_page_size(&self, size: u64) -> u64 {
        size.clamp(1, 1000)
    }

    /// 解析出的 DynamicFilterInfo；无过滤条件时返回 None
    pub fn parse_filters(&self) -> Option<&str> {
        self.filters
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "null")
    }

    /// 归一化后的关键字；空串 / 纯空白视为无关键字
    pub fn keyword_trimmed(&self) -> Option<&str> {
        self.keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// 是否请求“不分页返回全量”；仅由显式 all 参数触发，避免 pageSize 被误用为全量开关。
    pub fn fetch_all(&self) -> bool {
        self.all
    }
}

/// 统一分页响应：`{ items, total, summary? }`。
#[derive(Debug, Serialize, ToSchema)]
pub struct Page<T> {
    /// 当前页数据；显式请求 all=true 时为全量数据。
    pub items: Vec<T>,
    /// 符合条件的总记录数。
    pub total: u64,
    /// 服务端合计（跨页、按当前筛选条件聚合）；None 时不序列化，旧接口响应保持 `{ items, total }`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<HashMap<String, i64>>,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: u64) -> Self {
        Self {
            items,
            total,
            summary: None,
        }
    }

    /// 附加服务端合计（键为列 prop / 前端 summaryKey，值为整数合计，如金额分）。
    #[allow(dead_code)] // 框架公共 API：列表页合计
    pub fn with_summary(mut self, summary: HashMap<String, i64>) -> Self {
        self.summary = Some(summary);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_fetch_requires_explicit_all_flag() {
        let query: PageQuery =
            serde_json::from_str(r#"{"pageSize":1000}"#).expect("valid page query");
        assert!(!query.fetch_all());

        let query: PageQuery =
            serde_json::from_str(r#"{"pageSize":20,"all":true}"#).expect("valid full-fetch query");
        assert!(query.fetch_all());
    }
}
