//! 导入：CSV / xlsx 解析 → 逐行校验（dryRun）→ 事务写入。
//!
//! 关系列按当前库里的 `code / name → id` 解析，**不使用模板里的关系快照**。

use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::grid::relation::RelationMap;
use crate::shared::grid::spec;
use crate::shared::grid::{
    CellKind, GridColumn, GridEntity, GridScope, ImportError, ImportQuery, ImportReport,
};
use crate::shared::table_meta::TableMeta;
use axum::extract::Multipart;
use chrono::NaiveDateTime;
use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement, TransactionTrait, Value};
use std::collections::HashMap;

/// 一期单文件行数上限（同步导入，暂不做异步任务）。
pub const MAX_IMPORT_ROWS: usize = 5000;

#[derive(Debug, Clone)]
struct PreparedRow {
    row_no: u64,
    id: i64,
    /// (列名, 值)；值为 None 表示 NULL
    values: Vec<(&'static str, Option<String>)>,
    /// 自引用父级编码（父子同文件时第二轮回填）
    parent: Option<String>,
}

pub async fn import<E>(
    state: &AppState,
    scope: Option<GridScope>,
    external_prefix: Option<&str>,
    query: &ImportQuery,
    mut multipart: Multipart,
) -> AppResult<ImportReport>
where
    E: GridEntity,
    E::Model: TableMeta,
{
    let spec = spec::build::<E>();
    if spec.scope_column.is_some() && scope.is_none() {
        return Err(AppError::Validation("该表按归属列隔离，缺少归属值".into()));
    }

    let (file_name, bytes) = read_multipart(&mut multipart).await?;
    let (headers, rows) = parse_table(&file_name, &bytes, &spec.label)?;
    if rows.len() > MAX_IMPORT_ROWS {
        return Err(AppError::Validation(format!(
            "单次最多导入 {MAX_IMPORT_ROWS} 行，当前 {} 行，请拆分文件",
            rows.len()
        )));
    }

    let mut report = ImportReport {
        dry_run: query.dry_run.unwrap_or(false),
        total: rows.len() as u64,
        ..Default::default()
    };

    // 表头 → 列
    let mut mapping: Vec<Option<&GridColumn>> = Vec::with_capacity(headers.len());
    for header in &headers {
        let trimmed = header.trim();
        let found = spec
            .columns
            .iter()
            .find(|column| column.header == trimmed || column.name == trimmed)
            .or_else(|| {
                // 兼容「xxx编码 / xxx名称」这类短表头
                spec.columns
                    .iter()
                    .find(|column| column.name == "code" && trimmed.ends_with("编码"))
                    .or_else(|| {
                        spec.columns
                            .iter()
                            .find(|column| column.name == "name" && trimmed.ends_with("名称"))
                    })
            });
        // 归属列表头（如「所属部门」）是导出带出来的只读信息，静默跳过不告警
        let is_scope_header = found.is_none()
            && spec
                .scope_column
                .and_then(|name| spec.column(name))
                .is_some_and(|column| column.header == trimmed);
        if found.is_none() && !trimmed.is_empty() && !is_scope_header {
            report.warnings.push(format!("忽略未知列「{trimmed}」"));
        }
        mapping.push(found);
    }

    if !mapping.iter().any(|entry| entry.is_some()) {
        return Err(AppError::Validation(
            "表头无法识别，请使用「下载模板」生成的文件".into(),
        ));
    }

    // 关系表预加载（每个外键列一次查询；有归属列时只取本归属下的行）
    let mut relations: HashMap<&'static str, RelationMap> = HashMap::new();
    for column in spec.import_columns() {
        if let Some(table) = column.fk_table.as_deref() {
            let map = crate::shared::grid::relation::load(
                &state.public_db,
                table,
                scope,
            )
            .await?;
            relations.insert(column.name, map);
        }
    }

    // 逐行校验 + 组装
    let mut prepared: Vec<PreparedRow> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let row_no = (index + 2) as u64;
        match prepare_row(
            &spec,
            row_no,
            row,
            &mapping,
            &relations,
            scope,
            external_prefix,
            &mut report,
        ) {
            Ok(prepared_row) => prepared.push(prepared_row),
            Err(()) => {}
        }
    }

    report.valid = prepared.len() as u64;
    report.failed = report.total.saturating_sub(report.valid);

    if report.dry_run {
        return Ok(report);
    }

    let transaction = state.public_db.begin().await?;
    let mut inserted = 0u64;
    let mut skipped = 0u64;

    for row in &prepared {
        match insert_row(&transaction, &spec, row).await {
            Ok(affected) if affected > 0 => inserted += 1,
            Ok(_) => skipped += 1,
            Err(error) => {
                report.errors.push(ImportError {
                    row: row.row_no,
                    column: String::new(),
                    message: friendly_db_error(&error),
                });
            }
        }
    }

    // 自引用父级第二轮：先插行，再回填父级列
    if spec.has_parent {
        apply_parents(&transaction, &spec, &prepared, scope, &mut report).await?;
    }

    transaction.commit().await?;

    report.inserted = inserted;
    report.skipped = skipped;
    report.failed = report.total.saturating_sub(inserted + skipped);
    Ok(report)
}

/// 从 multipart 中取出上传文件（字段名 file/files），供业务专用导入端点复用。
pub(crate) async fn read_multipart(multipart: &mut Multipart) -> AppResult<(String, Vec<u8>)> {
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| AppError::Validation(format!("解析上传内容失败：{error}")))?
    {
        let name = field.name().unwrap_or_default().to_string();
        if name != "file" && name != "files" {
            continue;
        }
        let file_name = field.file_name().unwrap_or("import.csv").to_string();
        let bytes = field
            .bytes()
            .await
            .map_err(|error| AppError::Validation(format!("读取上传文件失败：{error}")))?;
        if bytes.is_empty() {
            return Err(AppError::Validation("上传文件为空".into()));
        }
        return Ok((file_name, bytes.to_vec()));
    }
    Err(AppError::Validation("未收到文件（字段名应为 file）".into()))
}

/// 解析上传的 xlsx/csv 为（表头, 数据行），供业务专用导入端点复用。
pub(crate) fn parse_table(
    file_name: &str,
    bytes: &[u8],
    preferred_sheet: &str,
) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".xlsx") || lower.ends_with(".xlsm") || lower.ends_with(".xls") {
        parse_xlsx(bytes, preferred_sheet)
    } else if lower.ends_with(".csv") || lower.ends_with(".txt") {
        parse_csv(bytes)
    } else {
        Err(AppError::Validation(
            "只支持 .xlsx 或 .csv 文件".into(),
        ))
    }
}

fn parse_csv(bytes: &[u8]) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    // UTF-8 严格解码失败则按 GB18030（Excel 中文另存常见）
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => {
            let (decoded, _, _) = encoding_rs::GB18030.decode(bytes);
            decoded.into_owned()
        }
    };
    let text = text.trim_start_matches('\u{feff}').to_string();

    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());

    let mut headers: Option<Vec<String>> = None;
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record
            .map_err(|error| AppError::Validation(format!("CSV 解析失败：{error}")))?;
        let cells: Vec<String> = record.iter().map(|cell| cell.trim().to_string()).collect();
        if cells.iter().all(|cell| cell.is_empty()) {
            continue;
        }
        match &headers {
            None => headers = Some(cells),
            Some(_) => rows.push(cells),
        }
    }
    let headers = headers.ok_or_else(|| AppError::Validation("文件没有表头".into()))?;
    Ok((headers, rows))
}

/// 读取主表：优先同名 sheet，其次第一张非关系表；关系表（`关系-*`）永不作为数据源。
fn parse_xlsx(bytes: &[u8], preferred_sheet: &str) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    use calamine::{Data, Reader};

    let cursor = std::io::Cursor::new(bytes.to_vec());
    let mut workbook = calamine::open_workbook_auto_from_rs(cursor)
        .map_err(|error| AppError::Validation(format!("xlsx 解析失败：{error}")))?;
    let names: Vec<String> = workbook.sheet_names().to_vec();
    if names.is_empty() {
        return Err(AppError::Validation("xlsx 没有工作表".into()));
    }
    let sheet = names
        .iter()
        .find(|name| name.as_str() == preferred_sheet)
        .or_else(|| names.iter().find(|name| !name.starts_with("关系")))
        .cloned()
        .ok_or_else(|| {
            AppError::Validation(format!(
                "文件里没找到「{preferred_sheet}」工作表，且其余均为关系表；请用下载的模板填写"
            ))
        })?;
    let range = workbook
        .worksheet_range(&sheet)
        .map_err(|error| AppError::Validation(format!("读取工作表失败：{error}")))?;

    let mut headers: Option<Vec<String>> = None;
    let mut rows = Vec::new();
    for row in range.rows() {
        let cells: Vec<String> = row.iter().map(cell_text).collect();
        if cells.iter().all(|cell| cell.is_empty()) {
            continue;
        }
        match &headers {
            None => headers = Some(cells),
            Some(_) => rows.push(cells),
        }
    }
    let headers = headers.ok_or_else(|| AppError::Validation("文件没有表头".into()))?;
    let _ = std::any::type_name::<Data>();
    Ok((headers, rows))
}

fn cell_text(cell: &calamine::Data) -> String {
    match cell {
        calamine::Data::Empty => String::new(),
        calamine::Data::Float(value) => {
            if (value.fract()).abs() < f64::EPSILON {
                format!("{}", *value as i64)
            } else {
                value.to_string()
            }
        }
        calamine::Data::Bool(value) => {
            if *value {
                "true".into()
            } else {
                "false".into()
            }
        }
        other => other.to_string().trim().to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_row(
    spec: &crate::shared::grid::GridSpec,
    row_no: u64,
    row: &[String],
    mapping: &[Option<&GridColumn>],
    relations: &HashMap<&'static str, RelationMap>,
    scope: Option<GridScope>,
    external_prefix: Option<&str>,
    report: &mut ImportReport,
) -> Result<PreparedRow, ()> {
    let mut errors = 0usize;
    let mut push_error = |column: &str, message: String| {
        report.errors.push(ImportError {
            row: row_no,
            column: column.to_string(),
            message,
        });
        errors += 1;
    };

    // 文件里的值：列名 → 原始文本
    let mut provided: HashMap<&'static str, String> = HashMap::new();
    for (index, column) in mapping.iter().enumerate() {
        if let Some(column) = column {
            let raw = row.get(index).map(String::as_str).unwrap_or_default().trim();
            if !raw.is_empty() {
                provided.insert(column.name, raw.to_string());
            }
        }
    }

    let id = crate::shared::idgen::next_id();
    let mut values: Vec<(&'static str, Option<String>)> = Vec::new();
    values.push(("id", Some(id.to_string())));
    // 归属列由实体声明、调用方给值，公共层不认识具体列名
    if let Some(scope) = scope {
        values.push((scope.column, Some(scope.value.to_string())));
    }

    let mut parent = None;

    for column in spec.import_columns() {
        let raw = provided.get(column.name).map(String::as_str);

        // 自引用父级：本轮不写，第二轮回填
        if column.name == "parent_id" && spec.has_parent {
            // 父子同文件导入：父行可能排在子行之后，这里只记录父编码，第二轮回填
            if let Some(text) = raw {
                parent = Some(text.to_string());
            }
            continue;
        }

        let text = match raw {
            Some(text) => Some(text.to_string()),
            None => {
                if let Some(default) = column.default_value {
                    default_text(default)
                } else if column.required {
                    push_error(&column.header, "必填项为空".into());
                    None
                } else {
                    None
                }
            }
        };

        let Some(text) = text else {
            values.push((column.name, None));
            continue;
        };

        // 枚举：接受代码或中文标签
        let text = if column.enum_options.is_empty() {
            text
        } else {
            let matched = column
                .enum_options
                .iter()
                .find(|(code, label)| code == text.trim() || label == text.trim())
                .map(|(code, _)| code.clone());
            match matched {
                Some(code) => code,
                None => {
                    let allowed: Vec<&str> = column
                        .enum_options
                        .iter()
                        .map(|(_, label)| label.as_str())
                        .collect();
                    push_error(
                        &column.header,
                        format!("取值「{text}」不合法，可选：{}", allowed.join(" / ")),
                    );
                    values.push((column.name, None));
                    continue;
                }
            }
        };

        // 长度
        if let Some(max) = column.max_length {
            if text.chars().count() > max {
                push_error(
                    &column.header,
                    format!("长度超过 {max} 个字符（当前 {}）", text.chars().count()),
                );
                values.push((column.name, None));
                continue;
            }
        }

        // 外键：code / name → id
        if let Some(map) = relations.get(column.name) {
            match map.resolve(&text) {
                Ok(id) => {
                    values.push((column.name, Some(id.to_string())));
                }
                Err(message) => {
                    push_error(&column.header, message);
                    values.push((column.name, None));
                }
            }
            continue;
        }

        // 类型校验
        match column.kind {
            CellKind::Int => {
                if text.parse::<i64>().is_err() {
                    push_error(&column.header, format!("「{text}」不是整数"));
                    values.push((column.name, None));
                    continue;
                }
            }
            CellKind::Bool => {
                let normalized = match text.trim() {
                    "是" | "true" | "TRUE" | "1" => "true".to_string(),
                    "否" | "false" | "FALSE" | "0" => "false".to_string(),
                    other => {
                        push_error(&column.header, format!("「{other}」不是布尔值（应填 是/否）"));
                        values.push((column.name, None));
                        continue;
                    }
                };
                values.push((column.name, Some(normalized)));
                continue;
            }
            CellKind::DateTime => {
                let parsed = NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S")
                    .or_else(|_| NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M"));
                match parsed {
                    Ok(value) => {
                        values.push((
                            column.name,
                            Some(value.format("%Y-%m-%d %H:%M:%S").to_string()),
                        ));
                    }
                    Err(_) => {
                        push_error(
                            &column.header,
                            format!("「{text}」不是时间（应填 2026-12-08 10:00:00）"),
                        );
                        values.push((column.name, None));
                    }
                }
                continue;
            }
            CellKind::Json => {
                if serde_json::from_str::<serde_json::Value>(&text).is_err() {
                    push_error(&column.header, format!("「{text}」不是合法 JSON"));
                    values.push((column.name, None));
                    continue;
                }
            }
            CellKind::Text => {}
        }

        values.push((column.name, Some(text)));
    }

    // 内部列兜底：乐观锁版本、时间戳、自动外部 ID
    if spec.columns.iter().any(|column| column.name == "version") {
        values.push(("version", Some("1".into())));
    }
    let now = chrono::Utc::now().naive_utc().format("%Y-%m-%d %H:%M:%S").to_string();
    for stamp in ["created_at", "updated_at"] {
        if spec.columns.iter().any(|column| column.name == stamp) {
            values.push((stamp, Some(now.clone())));
        }
    }
    if spec.has_external_id && !provided.contains_key("external_id") {
        let code = provided.get("code").cloned().unwrap_or_default();
        let generated = match external_prefix.filter(|prefix| !prefix.is_empty()) {
            Some(prefix) => format!("{prefix}-{}", code.trim().to_ascii_uppercase()),
            None => code.trim().to_ascii_uppercase(),
        };
        if generated.is_empty() {
            let column = spec
                .columns
                .iter()
                .find(|column| column.name == "external_id");
            if let Some(column) = column {
                push_error(&column.header, "缺少编码，无法生成外部 ID".into());
            }
        } else {
            values.push(("external_id", Some(generated)));
        }
    }

    if errors > 0 {
        return Err(());
    }

    Ok(PreparedRow {
        row_no,
        id,
        values,
        parent,
    })
}

fn default_text(default: &str) -> Option<String> {
    let trimmed = default.trim();
    if trimmed.eq_ignore_ascii_case("now()") {
        return Some(
            chrono::Utc::now()
                .naive_utc()
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
        );
    }
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn conflict_columns(spec: &crate::shared::grid::GridSpec, columns: &[&'static str]) -> Option<Vec<&'static str>> {
    let mut candidates: Vec<&Vec<&'static str>> = spec
        .unique_sets
        .iter()
        .filter(|set| set.iter().all(|name| columns.contains(name)))
        .collect();
    // 优先包含 code 的唯一索引（(归属列, code) 这种业务唯一键）
    candidates.sort_by_key(|set| !set.contains(&"code"));
    candidates.first().map(|set| (*set).clone())
}

async fn insert_row(
    txn: &DatabaseTransaction,
    spec: &crate::shared::grid::GridSpec,
    row: &PreparedRow,
) -> Result<u64, sea_orm::DbErr> {
    let spec_columns = &spec.columns;
    let mut names: Vec<&'static str> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    let mut sql_values = String::new();

    for (name, value) in &row.values {
        let column = spec_columns.iter().find(|column| column.name == *name);
        let kind = column.map(|column| column.kind).unwrap_or(CellKind::Text);
        // 空值且列有默认值：整列不写，交给数据库默认值（避免 NULL 撞 NOT NULL）
        let has_default = column.and_then(|column| column.default_value).is_some();
        let resolved: Option<&str> = match value {
            Some(text) => Some(text.as_str()),
            None if has_default => continue,
            // 文本列留空按空串写，其余仍写 NULL 交由数据库约束兜底
            None if matches!(kind, CellKind::Text) => Some(""),
            None => None,
        };
        if !names.is_empty() {
            sql_values.push_str(", ");
        }
        names.push(name);
        match resolved {
            Some(text) => {
                sql_values.push_str(&format!(
                    "CAST(${} AS {})",
                    values.len() + 1,
                    kind.pg_cast()
                ));
                values.push(Value::String(Some(text.to_string())));
            }
            None => sql_values.push_str("NULL"),
        }
    }

    let quoted: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
    let conflict = conflict_columns(spec, &names);
    let suffix = match conflict {
        Some(columns) if !columns.is_empty() => {
            let cols: Vec<String> = columns.iter().map(|name| format!("\"{name}\"")).collect();
            format!(" ON CONFLICT ({}) DO NOTHING", cols.join(", "))
        }
        _ => String::new(),
    };

    let sql = format!(
        "INSERT INTO \"{table}\" ({columns}) VALUES ({values}){suffix}",
        table = spec.table,
        columns = quoted.join(", "),
        values = sql_values,
    );

    let statement = Statement::from_sql_and_values(DbBackend::Postgres, sql, values);
    let result = txn.execute_raw(statement).await?;
    Ok(result.rows_affected())
}

async fn apply_parents(
    txn: &DatabaseTransaction,
    spec: &crate::shared::grid::GridSpec,
    rows: &[PreparedRow],
    scope: Option<GridScope>,
    report: &mut ImportReport,
) -> AppResult<()> {
    // 自引用列的列名从 spec 里取，不写死 parent_id
    let parent_column = spec
        .columns
        .iter()
        .find(|column| column.fk_table.as_deref() == Some(spec.table))
        .or_else(|| spec.columns.iter().find(|column| column.name == "parent_id"))
        .map(|column| column.name)
        .unwrap_or("parent_id");
    let column_label = spec
        .columns
        .iter()
        .find(|column| column.name == parent_column)
        .map(|column| column.header.clone())
        .unwrap_or_else(|| parent_column.to_string());

    for row in rows {
        let Some(parent_code) = row.parent.as_deref() else {
            continue;
        };
        // 先按编码找父，再按名称找父（导出渲染的是名称，两种写法都要能吃）
        let mut failure: Option<String> = None;
        let mut matched = false;
        for key_field in ["code", "name"] {
            match backfill_parent(txn, spec, parent_column, scope, row.id, key_field, parent_code)
                .await
            {
                Ok(affected) if affected > 0 => {
                    matched = true;
                    break;
                }
                Ok(_) => {}
                Err(error) => {
                    failure = Some(friendly_db_error(&error));
                    break;
                }
            }
        }
        if let Some(message) = failure {
            report.errors.push(ImportError {
                row: row.row_no,
                column: column_label.clone(),
                message,
            });
        } else if !matched {
            report.warnings.push(format!(
                "第 {} 行{column_label}「{parent_code}」不存在，已置空",
                row.row_no
            ));
        }
    }
    Ok(())
}

fn friendly_db_error(error: &sea_orm::DbErr) -> String {
    let raw = error.to_string();
    if raw.contains("duplicate key") {
        return "唯一键冲突：编码已存在".into();
    }
    if raw.contains("violates check constraint") {
        return format!("数据不满足约束：{raw}");
    }
    raw
}

/// 自引用父级回填：按 `key_field`（`code` / `name`）定位父行，返回受影响行数。
///
/// `UPDATE ... SET x = (SELECT ...)` 在子查询为空时也会把行更新成 NULL 并回报 1 行，
/// 所以补一个 `EXISTS` 守卫，父行不存在时受影响行数为 0，交给上层记警告。
async fn backfill_parent(
    txn: &DatabaseTransaction,
    spec: &crate::shared::grid::GridSpec,
    parent_column: &str,
    scope: Option<GridScope>,
    row_id: i64,
    key_field: &str,
    key_value: &str,
) -> Result<u64, sea_orm::DbErr> {
    let (sql, values) = match scope {
        Some(scope) => (
            format!(
                "UPDATE \"{table}\" SET \"{parent}\" = (SELECT \"id\" FROM \"{table}\" WHERE \"{scope_col}\" = $1 AND \"{key}\" = $2) WHERE \"id\" = $3 AND \"{scope_col}\" = $1 AND EXISTS (SELECT 1 FROM \"{table}\" WHERE \"{scope_col}\" = $1 AND \"{key}\" = $2)",
                table = spec.table,
                parent = parent_column,
                scope_col = scope.column,
                key = key_field,
            ),
            vec![
                Value::BigInt(Some(scope.value)),
                Value::String(Some(key_value.to_string())),
                Value::BigInt(Some(row_id)),
            ],
        ),
        None => (
            format!(
                "UPDATE \"{table}\" SET \"{parent}\" = (SELECT \"id\" FROM \"{table}\" WHERE \"{key}\" = $1) WHERE \"id\" = $2 AND EXISTS (SELECT 1 FROM \"{table}\" WHERE \"{key}\" = $1)",
                table = spec.table,
                parent = parent_column,
                key = key_field,
            ),
            vec![
                Value::String(Some(key_value.to_string())),
                Value::BigInt(Some(row_id)),
            ],
        ),
    };
    let statement = Statement::from_sql_and_values(DbBackend::Postgres, sql, values);
    Ok(txn.execute_raw(statement).await?.rows_affected())
}
