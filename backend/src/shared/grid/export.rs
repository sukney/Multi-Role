//! 流式 CSV 导出：分批 1000 行取数，内存不随行数线性增长。

use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::grid::relation::RelationMap;
use crate::shared::grid::spec;
use crate::shared::grid::{CellKind, ExportQuery, GridColumn, GridEntity, GridScope, export_limit_error};
use crate::shared::query::{DynamicFilterColumn, PageQuery, prepare_select};
use crate::shared::table_meta::TableMeta;
use axum::body::{Body, Bytes};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use futures_util::stream;
use sea_orm::{
    ColumnTrait, DatabaseConnection, PaginatorTrait, QueryFilter, QuerySelect,
};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

/// 单次导出的硬上限：超过直接 400，避免长事务拖住数据库。
pub const MAX_EXPORT_ROWS: u64 = 500_000;
/// 每批取数条数。
pub const BATCH_SIZE: u64 = 1000;

pub async fn export_csv<E>(
    state: &AppState,
    scope: Option<GridScope>,
    restrict_ids: Option<&[i64]>,
    fallback_tz: Option<&str>,
    q: &ExportQuery,
) -> AppResult<Response>
where
    E: GridEntity,
    E::Model: TableMeta,
    E::Column: DynamicFilterColumn + Copy + ColumnTrait,
    E::Model: Send + Sync,
{
    let spec = spec::build::<E>();
    if spec.scope_column.is_some() && scope.is_none() {
        return Err(AppError::Validation("该表按归属列隔离，缺少归属值".into()));
    }

    let selected: Vec<GridColumn> = match q.columns.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => {
            let wanted: HashSet<&str> = raw.split(',').map(str::trim).collect();
            spec.export_columns()
                .filter(|column| wanted.contains(column.name))
                .cloned()
                .collect()
        }
        _ => spec.export_columns().cloned().collect(),
    };
    if selected.is_empty() {
        return Err(AppError::Validation("没有可导出的列".into()));
    }

    let mut select = E::find();
    if let Some(scope) = scope {
        let column = E::column_of(scope.column).ok_or_else(|| {
            AppError::internal(format!("实体缺少归属列 {}", scope.column))
        })?;
        select = select.filter(column.eq(scope.value));
    } else if let Some(ids) = restrict_ids.filter(|ids| !ids.is_empty()) {
        // 平台级表（无归属列）也要按账号可见范围收口，避免越权导出
        let ids: Vec<i64> = ids.to_vec();
        let column =
            E::column_of("id").ok_or_else(|| AppError::internal("实体缺少 id 列"))?;
        select = select.filter(column.is_in(ids));
    }

    let query: PageQuery = q.as_page_query();
    let select = prepare_select(select, &query)?;

    let total = select.clone().count(&state.public_db).await?;
    if total > MAX_EXPORT_ROWS {
        return Err(export_limit_error(MAX_EXPORT_ROWS));
    }

    // 外键表按 code/name 预加载一次，渲染时用名称替代裸 ID
    let mut relations: HashMap<&'static str, RelationMap> = HashMap::new();
    for column in &selected {
        if let Some(table) = column.fk_table.as_deref() {
            let map = crate::shared::grid::relation::load(
                &state.public_db,
                table,
                None, // 导出只读取展示名，跨归属的历史引用也要能渲染
            )
            .await?;
            relations.insert(column.name, map);
        }
    }

    let tz = resolve_timezone(q.tz.as_deref(), fallback_tz);
    let header_line = csv_header(&selected);
    let file_name = file_name(&spec.label);

    let db: DatabaseConnection = state.public_db.clone();
    let batch = BATCH_SIZE;
    let stream_state = (select, 0u64, selected.clone(), relations, tz);
    let stream = stream::unfold(
        (Some(stream_state), String::from("\u{feff}") + &header_line, Some(total)),
        move |(state_opt, first_chunk, remaining)| {
            let db = db.clone();
            async move {
                let (select, offset, columns, relations, tz) = state_opt?;
                let rows = select
                    .clone()
                    .limit(batch)
                    .offset(offset)
                    .into_json()
                    .all(&db)
                    .await;
                let rows = match rows {
                    Ok(rows) => rows,
                    Err(error) => {
                        tracing::warn!("导出分批取数失败：{error}");
                        return Some((
                            Ok(Bytes::new()),
                            (None, String::new(), None),
                        ));
                    }
                };
                if rows.is_empty() {
                    // 空表也要交出表头，否则前端拿到的是 0 字节文件
                    if offset == 0 {
                        return Some((Ok::<Bytes, std::io::Error>(Bytes::from(first_chunk)), (None, String::new(), None)));
                    }
                    return None;
                }
                let fetched = rows.len() as u64;
                let mut buffer = first_chunk;
                for row in &rows {
                    buffer.push_str(&csv_row(&columns, row, tz, &relations));
                }
                let next_remaining = remaining.map(|left| left.saturating_sub(fetched));
                Some((
                    Ok::<Bytes, std::io::Error>(Bytes::from(buffer)),
                    (
                        Some((select, offset + fetched, columns, relations, tz)),
                        String::new(),
                        next_remaining,
                    ),
                ))
            }
        },
    );

    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            // 纯 ASCII 兜底名：HTTP 头里放原始中文会被当成 Latin-1 乱码，中文名只走 filename*
            "attachment; filename=\"export.csv\"; filename*=UTF-8''{}",
            percent_encoding::utf8_percent_encode(
                &format!("{file_name}.csv"),
                percent_encoding::NON_ALPHANUMERIC
            )
        ))
        .map_err(|error| AppError::internal(format!("生成下载文件名失败：{error}")))?,
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-export-rows",
        HeaderValue::from_str(&total.to_string())
            .map_err(|error| AppError::internal(error.to_string()))?,
    );
    headers.insert(
        "x-export-timezone",
        HeaderValue::from_str(&tz.name())
            .map_err(|error| AppError::internal(error.to_string()))?,
    );
    Ok(response)
}

/// 自定义列导出：调用方已把每行渲染成字符串（联表 / 按账号隔离的列表用它），
/// 这里只负责 CSV 编码与下载响应，不认识任何业务列。
pub fn export_rendered(label: &str, headers: &[&str], rows: &[Vec<String>]) -> AppResult<Response> {
    let mut buffer = String::from("\u{feff}");
    buffer.push_str(&csv_line(&headers.iter().map(|header| header.to_string()).collect::<Vec<_>>()));
    for row in rows {
        buffer.push_str(&csv_line(row));
    }

    let mut response = Response::new(Body::from(buffer));
    *response.status_mut() = StatusCode::OK;
    let file_name = file_name(label);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"export.csv\"; filename*=UTF-8''{}",
            percent_encoding::utf8_percent_encode(
                &format!("{file_name}.csv"),
                percent_encoding::NON_ALPHANUMERIC
            )
        ))
        .map_err(|error| AppError::internal(format!("生成下载文件名失败：{error}")))?,
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-export-rows",
        HeaderValue::from_str(&rows.len().to_string())
            .map_err(|error| AppError::internal(error.to_string()))?,
    );
    Ok(response)
}

fn csv_line(cells: &[String]) -> String {
    let mut line = String::new();
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        line.push_str(&escape_csv(cell));
    }
    line.push_str("\r\n");
    line
}

fn file_name(label: &str) -> String {    let safe: String = label
        .chars()
        .filter(|ch| !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let stamp = chrono::Utc::now()
        .with_timezone(&chrono_tz::Asia::Shanghai)
        .format("%Y%m%d");
    format!("{safe}_{stamp}")
}

fn csv_header(columns: &[GridColumn]) -> String {
    let mut line = String::new();
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        line.push_str(&escape_csv(&column.header));
    }
    line.push_str("\r\n");
    line
}

fn csv_row(
    columns: &[GridColumn],
    row: &serde_json::Value,
    tz: Tz,
    relations: &HashMap<&'static str, RelationMap>,
) -> String {
    let mut line = String::new();
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        let text = render(column, row.get(column.name), tz, relations);
        line.push_str(&escape_csv(&text));
    }
    line.push_str("\r\n");
    line
}

pub fn render(
    column: &GridColumn,
    value: Option<&serde_json::Value>,
    tz: Tz,
    relations: &HashMap<&'static str, RelationMap>,
) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if value.is_null() {
        return String::new();
    }

    // 外键列导出名称，避免把雪花 ID 带到文件里
    if let Some(map) = relations.get(column.name) {
        if let Some(id) = as_i64(value) {
            return map.display(id).unwrap_or_default().to_string();
        }
    }

    match column.kind {
        CellKind::Bool => match value {
            serde_json::Value::Bool(true) => "是".into(),
            serde_json::Value::Bool(false) => "否".into(),
            other => other.to_string(),
        },
        CellKind::Int => as_i64(value)
            .map(|number| render_int(column, number))
            .unwrap_or_else(|| value.to_string()),
        CellKind::DateTime => render_datetime(value, tz, column.naive_local),
        CellKind::Json => {
            // 结构化字段导出文本 JSON，便于二次解析
            value.as_str().unwrap_or(&value.to_string()).to_string()
        }
        CellKind::Text => {
            let raw = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
            // 枚举中文
            if !column.enum_options.is_empty() {
                if let Some((_, label)) = column
                    .enum_options
                    .iter()
                    .find(|(code, _)| code == &raw)
                {
                    return label.clone();
                }
            }
            raw
        }
    }
}

/// 整数列渲染：按 `grid_scale` 缩放到人性化单位（金额「分 → 元」），
/// 并按 `grid_zero_unlimited` 把 0 渲染成「不限」。
fn render_int(column: &GridColumn, number: i64) -> String {
    if column.zero_unlimited && number == 0 {
        return "不限".into();
    }
    let Some(scale) = column.scale else {
        return number.to_string();
    };
    if scale == 0 {
        return number.to_string();
    }
    let divisor = 10i64.saturating_pow(scale as u32);
    let scaled = number as i128;
    let sign = if scaled < 0 { "-" } else { "" };
    let abs = scaled.unsigned_abs();
    let int_part = abs / (divisor as u128);
    let frac_part = abs % (divisor as u128);
    format!(
        "{sign}{int_part}.{frac_part:0width$}",
        width = scale as usize
    )
}

fn as_i64(value: &serde_json::Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().and_then(|value| i64::try_from(value).ok()))
        .or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
}

fn render_datetime(value: &serde_json::Value, tz: Tz, naive_local: bool) -> String {
    let Some(raw) = value.as_str() else {
        return value.to_string();
    };
    if let Ok(parsed) = DateTime::parse_from_rfc3339(raw) {
        if naive_local {
            // 带偏移的时间戳本身就是绝对时刻，仍按目标时区展示
            return parsed
                .with_timezone(&tz)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
        }
        return parsed
            .with_timezone(&tz)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(raw, format) {
            if naive_local {
                // 列里存的就是本地墙钟（站点/前端直接写本地时间），不再叠加时差
                return naive.format("%Y-%m-%d %H:%M:%S").to_string();
            }
            // 数据库会话时区固定 UTC，naive 时间按 UTC 解释
            if let Some(utc) = Utc.from_local_datetime(&naive).single() {
                return utc
                    .with_timezone(&tz)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string();
            }
        }
    }
    raw.to_string()
}

fn escape_csv(text: &str) -> String {
    // 公式注入防护：Excel 会把 = + - @ 开头的单元格当公式
    let guarded = if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if guarded.contains(['"', ',', '\r', '\n']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// 时区：请求传入的 IANA 名优先；非法或未传时回落到调用方给的默认时区，再回落到平台默认。
pub fn resolve_timezone(requested: Option<&str>, fallback: Option<&str>) -> Tz {
    if let Some(name) = requested.map(str::trim).filter(|name| !name.is_empty()) {
        if let Ok(tz) = Tz::from_str(name) {
            return tz;
        }
        tracing::warn!("忽略非法时区参数：{name}");
    }
    if let Some(name) = fallback.map(str::trim).filter(|name| !name.is_empty()) {
        if let Ok(tz) = Tz::from_str(name) {
            return tz;
        }
    }
    chrono_tz::Asia::Shanghai
}

/// 供导入复用：把数据库返回的 naive UTC 时间格式化成目标时区字符串。
pub fn format_naive_utc(naive: NaiveDateTime, tz: Tz) -> String {
    Utc.from_local_datetime(&naive)
        .single()
        .map(|utc| utc.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| naive.format("%Y-%m-%d %H:%M:%S").to_string())
}


