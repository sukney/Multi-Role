//! 通用动态过滤 / 排序 / 分页查询层。
//!
//! 设计要点：
//! - 每个参与列表查询的实体 `Column` 通过 [`DynamicFilterColumn::resolve`] 维护一份
//!   **字段白名单**（前端 field → 数据库列 + 值类型）。用户传入的字段名只会用来匹配白名单，
//!   实际 SQL 里引用的是白名单常量列，从根本上杜绝注入。
//! - 白名单不再是集中手工维护：实体字段标 `#[column_meta(filter)]` 即进入白名单，
//!   值类型由字段 Rust 类型推导（见 `entity-meta`），关键字列由 `#[table_meta(keyword = [...])]` 声明。
//! - [`build_condition`] 把 DynamicFilterInfo 翻译成 SeaORM `Condition`。
//! - [`prepare_select`] 应用过滤 + 排序；[`paginate_select`] 在其基础上加分页并回带总数。

pub mod dynamic_filter;
pub mod page;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use sea_orm::sea_query::SimpleExpr;
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, ExprTrait, FromQueryResult, Order,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Select, Value,
};

use crate::shared::errors::{AppError, AppResult};
pub use dynamic_filter::{DynamicFilterInfo, FilterLogic};
pub use page::{Page, PageQuery};

pub use dynamic_filter::operators as op;

/// 字段底层值类型，决定操作符可用性与 JSON → Value 的转换方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Text,
    Int,
    Bool,
    Date,
}

/// 实体列的动态过滤解析能力。对每个参与列表查询的 `Column` 实现。
pub trait DynamicFilterColumn: ColumnTrait {
    /// field（前端列 prop）→ (数据库列, 值类型)。不在白名单内返回 None。
    fn resolve(field: &str) -> Option<(Self, ValueKind)>;

    /// 参与关键字模糊查询的字段列表（field 名，需同时在 resolve 白名单内且为 Text 类型）。
    /// 默认空列表，表示该实体不支持关键字查询。
    fn keyword_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// 该 trait 的实现全部由 `entity-meta` 的 `#[table_meta]` 宏按实体字段生成：
/// 标了 `#[column_meta(filter)]` 的列进入白名单（值类型由 Rust 类型推导），
/// `#[table_meta(keyword = [...])]` 声明关键字列。此处不再保留手写实现入口。

/// 把 DynamicFilterInfo 转成 SeaORM `Condition`。
/// 未识别的字段被忽略；未识别的操作符返回校验错误。
pub fn build_condition<C>(info: &DynamicFilterInfo) -> AppResult<Condition>
where
    C: DynamicFilterColumn + Copy,
{
    let mut cond = match info.logic {
        FilterLogic::And => Condition::all(),
        FilterLogic::Or => Condition::any(),
    };
    for leaf in &info.filters {
        let Some((col, kind)) = C::resolve(&leaf.field) else {
            continue;
        };
        let expr = build_leaf(col, kind, &leaf.operator, &leaf.value)?;
        cond = cond.add(expr);
    }
    // 递归处理子分组：每个子节点作为一个整体条件并入本层 logic。
    for group in &info.groups {
        cond = cond.add(build_condition::<C>(group)?);
    }
    Ok(cond)
}

fn build_leaf<C: ColumnTrait>(
    col: C,
    kind: ValueKind,
    operator: &str,
    value: &serde_json::Value,
) -> AppResult<SimpleExpr> {
    let expr = match operator {
        op::EQUAL => col.eq(scalar_to_value(kind, value)?),
        op::NOT_EQUAL => col.ne(scalar_to_value(kind, value)?),
        op::CONTAINS => col.contains(as_text(value)?),
        op::NOT_CONTAINS => col.not_like(like_pattern(value)?),
        op::STARTS_WITH => col.starts_with(as_text(value)?),
        op::ENDS_WITH => col.ends_with(as_text(value)?),
        op::GREATER_THAN => col.gt(scalar_to_value(kind, value)?),
        op::GREATER_THAN_OR_EQUAL => col.gte(scalar_to_value(kind, value)?),
        op::LESS_THAN => col.lt(scalar_to_value(kind, value)?),
        op::LESS_THAN_OR_EQUAL => col.lte(scalar_to_value(kind, value)?),
        op::DATE_RANGE if kind == ValueKind::Date => {
            let (a, b) = range_items(value)?;
            // 日期范围统一为半开区间，结束时间由前端传次日零点，避免微秒边界漏数据。
            col.gte(scalar_to_value(kind, a)?)
                .and(col.lt(parse_date_range_end_exclusive(b)?))
        }
        op::RANGE | op::DATE_RANGE => {
            let (a, b) = range_pair(kind, value)?;
            col.between(a, b)
        }
        op::ANY => col.is_in(vec_to_values(kind, value)?),
        op::NOT_ANY => col.is_not_in(vec_to_values(kind, value)?),
        other => {
            return Err(AppError::Validation(format!("不支持的过滤操作符: {other}")));
        }
    };
    Ok(expr)
}

/// 应用过滤 + 排序（不加分页），返回可继续消费的 Select。
pub fn prepare_select<E, C>(mut select: Select<E>, q: &PageQuery) -> AppResult<Select<E>>
where
    E: EntityTrait<Column = C>,
    C: DynamicFilterColumn + Copy,
{
    if let Some(raw) = q.parse_filters() {
        let info: DynamicFilterInfo = serde_json::from_str(raw)
            .map_err(|e| AppError::Validation(format!("过滤条件解析失败: {e}")))?;
        select = select.filter(build_condition::<C>(&info)?);
    }

    // 关键字模糊查询：对实体声明的 Text 类型 keyword 列做 OR contains
    if let Some(kw) = q.keyword_trimmed() {
        let mut cond = Condition::any();
        let mut matched = false;
        for field in C::keyword_fields() {
            if let Some((col, ValueKind::Text)) = C::resolve(field) {
                cond = cond.add(col.contains(kw));
                matched = true;
            }
        }
        if matched {
            select = select.filter(cond);
        }
    }

    if let (Some(field), Some(order)) = (q.sort_by.as_deref(), q.sort_order.as_deref()) {
        if let Some((col, _)) = C::resolve(field) {
            let ord = if order.eq_ignore_ascii_case("desc") {
                Order::Desc
            } else {
                Order::Asc
            };
            select = select.order_by(col, ord);
        }
    }

    Ok(select)
}

/// 过滤 + 排序 + 分页，返回 `(当前页数据, 总条数)`。
/// 当请求显式携带 `all=true`（导出 / 全量场景）时不分页，返回全部并以其长度为总数。
pub async fn paginate_select<'db, E, C>(
    select: Select<E>,
    q: &PageQuery,
    db: &'db DatabaseConnection,
) -> AppResult<(Vec<E::Model>, u64)>
where
    E: EntityTrait<Column = C>,
    C: DynamicFilterColumn + Copy,
    E::Model: FromQueryResult + Sized + Send + Sync + 'db,
{
    let select = prepare_select(select, q)?;

    if q.fetch_all() {
        let items = select.all(db).await?;
        let total = items.len() as u64;
        return Ok((items, total));
    }

    let total = select.clone().count(db).await?;
    let page_size = q.page_size();
    let offset = (q.page() - 1) * page_size;
    let items = select.limit(page_size).offset(offset).all(db).await?;
    Ok((items, total))
}

/// 过滤 + 排序 + 分页，结果按自定义行类型 [`FromQueryResult`] 组装。
///
/// 与 [`paginate_select`] 的唯一区别是允许返回值不是实体 Model——
/// 供 LEFT JOIN 联表列表使用（例如明细行附带关联名称）。
#[allow(dead_code)] // 框架公共 API：联表列表分页
pub async fn paginate_as<'db, E, C, M>(
    select: Select<E>,
    q: &PageQuery,
    db: &'db DatabaseConnection,
) -> AppResult<Page<M>>
where
    E: EntityTrait<Column = C>,
    C: DynamicFilterColumn + Copy,
    E::Model: FromQueryResult + Sized + Send + Sync + 'db,
    M: FromQueryResult + Send + Sync + 'db,
{
    let select = prepare_select(select, q)?;

    if q.fetch_all() {
        let items = select.into_model::<M>().all(db).await?;
        let total = items.len() as u64;
        return Ok(Page::new(items, total));
    }

    let total = select.clone().count(db).await?;
    let page_size = q.page_size();
    let offset = (q.page() - 1) * page_size;
    let items = select
        .limit(page_size)
        .offset(offset)
        .into_model::<M>()
        .all(db)
        .await?;
    Ok(Page::new(items, total))
}

/// 仅当请求**未指定排序字段**时应用兜底默认排序。
///
/// 列表 handler 若无条件 `order_by`，会先于 [`prepare_select`] 追加的用户排序进入 SQL，
/// 使其退化为第二顺位（`ORDER BY 默认列, 用户列`），导致“点表头没反应”。
/// 用本函数包裹默认排序即可让用户点选的排序成为唯一主排序。
pub fn apply_default_order<E, F>(select: Select<E>, q: &PageQuery, default: F) -> Select<E>
where
    E: EntityTrait,
    F: FnOnce(Select<E>) -> Select<E>,
{
    if q.sort_by.is_some() {
        select
    } else {
        default(select)
    }
}

// ============================================================================
// 分区日志查询的默认日期窗口（触发分区裁剪，避免全分区扫描）
// ============================================================================

/// 日志列表默认查询窗口（天）：请求未带 `created_at` 过滤时兜底。
/// 日志表按 `created_at` 每日 RANGE 分区，带上下界的谓词可让 PG 只扫描窗口内的分区。
pub const LOG_DEFAULT_WINDOW_DAYS: i64 = 7;

/// 默认日志查询窗口起点（UTC naive，`now - LOG_DEFAULT_WINDOW_DAYS` 天）。
pub fn log_window_start() -> NaiveDateTime {
    chrono::Utc::now().naive_utc() - chrono::Duration::days(LOG_DEFAULT_WINDOW_DAYS)
}

/// 判断请求过滤（含递归分组）是否已引用某字段。用于决定是否需要注入默认日期窗口。
pub fn filters_reference_field(q: &PageQuery, field: &str) -> bool {
    let Some(raw) = q.parse_filters() else {
        return false;
    };
    let Ok(info) = serde_json::from_str::<DynamicFilterInfo>(raw) else {
        return false;
    };
    node_references_field(&info, field)
}

fn node_references_field(node: &DynamicFilterInfo, field: &str) -> bool {
    node.filters.iter().any(|f| f.field == field)
        || node.groups.iter().any(|g| node_references_field(g, field))
}

// ============================================================================
// JSON Value -> sea_orm::Value 转换
// ============================================================================

fn scalar_to_value(kind: ValueKind, v: &serde_json::Value) -> AppResult<Value> {
    Ok(match kind {
        ValueKind::Text => Value::String(Some(as_text(v)?)),
        ValueKind::Int => Value::BigInt(Some(as_i64(v)?)),
        ValueKind::Bool => Value::Bool(Some(as_bool(v))),
        ValueKind::Date => Value::ChronoDateTime(Some(parse_datetime(v, false)?)),
    })
}

fn vec_to_values(kind: ValueKind, v: &serde_json::Value) -> AppResult<Vec<Value>> {
    let items = split_list(v);
    if items.is_empty() {
        return Err(AppError::Validation("过滤值列表为空".to_string()));
    }
    items.iter().map(|x| scalar_to_value(kind, x)).collect()
}

fn range_items(v: &serde_json::Value) -> AppResult<(&serde_json::Value, &serde_json::Value)> {
    match v {
        serde_json::Value::Array(a) if a.len() >= 2 => Ok((&a[0], &a[1])),
        _ => Err(AppError::Validation("范围过滤需要两个值".to_string())),
    }
}

fn range_pair(kind: ValueKind, v: &serde_json::Value) -> AppResult<(Value, Value)> {
    let (a, b) = range_items(v)?;
    Ok(match kind {
        ValueKind::Date => {
            let start = parse_datetime(a, false)?;
            let end = parse_datetime(b, true)?;
            (
                Value::ChronoDateTime(Some(start)),
                Value::ChronoDateTime(Some(end)),
            )
        }
        _ => (scalar_to_value(kind, a)?, scalar_to_value(kind, b)?),
    })
}

fn split_list(v: &serde_json::Value) -> Vec<serde_json::Value> {
    match v {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::String(s) => s
            .split(',')
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .map(|t| serde_json::Value::String(t.to_string()))
            .collect(),
        other => vec![other.clone()],
    }
}

fn like_pattern(v: &serde_json::Value) -> AppResult<String> {
    Ok(format!("%{}%", as_text(v)?))
}

fn as_text(v: &serde_json::Value) -> AppResult<String> {
    Ok(match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    })
}

fn as_i64(v: &serde_json::Value) -> AppResult<i64> {
    match v {
        serde_json::Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .ok_or_else(|| AppError::Validation("数值过滤值非法".to_string())),
        serde_json::Value::String(s) => s
            .trim()
            .parse::<i64>()
            .map_err(|_| AppError::Validation("数值过滤值非法".to_string())),
        _ => Err(AppError::Validation("数值过滤值非法".to_string())),
    }
}

fn as_bool(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::String(s) => s.eq_ignore_ascii_case("true") || s == "1",
        serde_json::Value::Number(n) => n.as_i64().map(|i| i != 0).unwrap_or(false),
        _ => false,
    }
}

/// 解析 UTC 日期时间；无时区后缀的旧格式按 UTC 解释。
/// `end_of_day` 为 true 时把纯日期补到当天 23:59:59.999999。
pub(crate) fn parse_datetime(v: &serde_json::Value, end_of_day: bool) -> AppResult<NaiveDateTime> {
    let s = as_text(v)?;
    let s = s.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(dt.with_timezone(&Utc).naive_utc());
    }
    const DT_FORMATS: [&str; 4] = [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
    ];
    for fmt in DT_FORMATS {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(dt);
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        let time = if end_of_day {
            d.and_hms_nano_opt(23, 59, 59, 999_999_000)
        } else {
            d.and_hms_opt(0, 0, 0)
        };
        if let Some(dt) = time {
            return Ok(dt);
        }
    }
    Err(AppError::Validation(format!("日期过滤值非法: {s}")))
}

/// 日期范围的排他上界：纯日期取次日零点，RFC3339/日期时间取原值。
pub(crate) fn parse_date_range_end_exclusive(v: &serde_json::Value) -> AppResult<Value> {
    let s = as_text(v)?;
    if let Ok(date) = NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d") {
        let next = date
            .succ_opt()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .ok_or_else(|| AppError::Validation(format!("日期范围上界溢出: {s}")))?;
        return Ok(Value::ChronoDateTime(Some(next)));
    }
    Ok(Value::ChronoDateTime(Some(parse_datetime(v, false)?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rfc3339_inputs_are_normalized_to_utc() {
        assert_eq!(
            parse_datetime(&json!("2026-11-25T04:23:44Z"), false).unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 25)
                .unwrap()
                .and_hms_opt(4, 23, 44)
                .unwrap()
        );
        assert_eq!(
            parse_datetime(&json!("2026-11-25T12:23:44+08:00"), false).unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 25)
                .unwrap()
                .and_hms_opt(4, 23, 44)
                .unwrap()
        );
    }

    #[test]
    fn legacy_naive_inputs_remain_utc() {
        assert_eq!(
            parse_datetime(&json!("2026-11-25 04:23:44"), false).unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 25)
                .unwrap()
                .and_hms_opt(4, 23, 44)
                .unwrap()
        );
    }

    #[test]
    fn date_range_end_is_next_utc_midnight() {
        let Value::ChronoDateTime(Some(end)) =
            parse_date_range_end_exclusive(&json!("2026-11-25")).unwrap()
        else {
            panic!("expected chrono datetime");
        };
        assert_eq!(
            end,
            NaiveDate::from_ymd_opt(2026, 11, 26)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        );
    }
}
