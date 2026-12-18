//! 表级索引与 PostgreSQL 分区结构同步。

use anyhow::{ensure, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime};
use sea_orm::sea_query::{Alias, Index, IndexOrder, PostgresQueryBuilder, Table};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait, Iden, Iterable, PrimaryKeyToColumn,
    Statement, Value,
};
use std::collections::HashSet;

use crate::shared::table_meta::{
    CheckMeta, ForeignKeyAction, ForeignKeyMeta, IndexMeta, PartitionMeta, PartitionStrategy,
    TableMeta,
};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PartitionMaintenance {
    pub ensured: usize,
    pub dropped: usize,
}

fn quote_text(value: &str) -> String {
    value.replace('\'', "''")
}

fn quote_ident(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn qualified(schema: &str, table: &str) -> String {
    format!("{}.{}", quote_ident(schema), quote_ident(table))
}

async fn exec(conn: &impl ConnectionTrait, sql: &str) -> Result<()> {
    conn.execute_raw(Statement::from_string(conn.get_database_backend(), sql))
        .await?;
    Ok(())
}

async fn scalar_string(conn: &impl ConnectionTrait, sql: &str) -> Result<Option<String>> {
    let row = conn
        .query_one_raw(Statement::from_string(conn.get_database_backend(), sql))
        .await?;
    Ok(row.and_then(|row| row.try_get_by_index::<String>(0).ok()))
}

async fn table_exists(conn: &impl ConnectionTrait, schema: &str, table: &str) -> Result<bool> {
    Ok(scalar_string(
        conn,
        &format!(
            "SELECT table_name FROM information_schema.tables WHERE table_schema='{}' AND table_name='{}'",
            quote_text(schema),
            quote_text(table)
        ),
    )
    .await?
    .is_some())
}

pub async fn is_partitioned_table(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
) -> Result<bool> {
    Ok(scalar_string(
        conn,
        &format!(
            "SELECT c.relname FROM pg_partitioned_table pt JOIN pg_class c ON c.oid=pt.partrelid \
             JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='{}' AND c.relname='{}'",
            quote_text(schema),
            quote_text(table)
        ),
    )
    .await?
    .is_some())
}

/// 从实体列定义生成 PostgreSQL 分区父表，主键自动扩展为“原主键 + 分区键”。
pub fn build_partitioned_create<E>(
    schema: &str,
    table: &str,
    partition: PartitionMeta,
) -> Result<String>
where
    E: EntityTrait,
    E::Model: TableMeta,
{
    ensure!(
        E::Column::iter().any(|column| column.to_string() == partition.column),
        "{schema}.{table}: 分区列 {} 不存在",
        partition.column
    );
    let mut statement = Table::create()
        .table((Alias::new(schema), Alias::new(table)))
        .if_not_exists()
        .to_owned();
    let mut primary_columns = Vec::new();
    for column in E::Column::iter() {
        let name = column.to_string();
        let def = column.def();
        if def.is_unique() {
            ensure!(
                name == partition.column,
                "{schema}.{table}: 分区表单列唯一约束只能位于分区键 {name}"
            );
        }
        let definition = crate::shared::auto_schema::build_entity_column_def::<E>(column, false)?;
        statement.col(definition);
    }
    for key in E::PrimaryKey::iter() {
        primary_columns.push(key.into_column().to_string());
    }
    ensure!(
        !primary_columns.is_empty(),
        "{schema}.{table}: 分区表必须有主键"
    );
    if !primary_columns.contains(&partition.column.to_string()) {
        primary_columns.push(partition.column.to_string());
    }
    let mut primary = Index::create();
    for column in &primary_columns {
        primary.col(Alias::new(column));
    }
    statement.primary_key(&mut primary);
    match partition.strategy {
        PartitionStrategy::RangeDay
        | PartitionStrategy::RangeMonth
        | PartitionStrategy::RangeYear => {
            statement.partition_by_range([Alias::new(partition.column)]);
        }
        PartitionStrategy::Hash => {
            statement.partition_by_hash([Alias::new(partition.column)]);
        }
        PartitionStrategy::List => {
            statement.partition_by_list([Alias::new(partition.column)]);
        }
    }
    Ok(statement.to_string(PostgresQueryBuilder))
}

pub fn build_index_create(schema: &str, table: &str, index: &IndexMeta) -> String {
    // 部分索引（WHERE 谓词）与表达式索引都无法由 sea_query 的 IndexBuilder 表达，统一走文本拼装。
    let needs_text_sql = index.predicate.is_some()
        || index
            .columns
            .iter()
            .any(|column| column.expression.is_some());
    if needs_text_sql {
        let columns = index
            .columns
            .iter()
            .map(|column| {
                let definition = column
                    .expression
                    .map(str::to_string)
                    .unwrap_or_else(|| quote_ident(column.name));
                format!(
                    "{definition} {}",
                    if column.descending { "DESC" } else { "ASC" }
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let predicate = index
            .predicate
            .map(|predicate| format!(" WHERE {predicate}"))
            .unwrap_or_default();
        return format!(
            "CREATE {}INDEX IF NOT EXISTS {} ON {} ({columns}){predicate}",
            if index.unique { "UNIQUE " } else { "" },
            quote_ident(index.name),
            qualified(schema, table)
        );
    }
    let mut statement = Index::create();
    statement
        .name(index.name)
        .table((Alias::new(schema), Alias::new(table)))
        .if_not_exists();
    if index.unique {
        statement.unique();
    }
    for column in index.columns {
        let order = if column.descending {
            IndexOrder::Desc
        } else {
            IndexOrder::Asc
        };
        statement.col((Alias::new(column.name), order));
    }
    statement.to_string(PostgresQueryBuilder)
}

/// 校验已有同名索引；缺失则创建，定义冲突时不改动原索引并立即失败。
pub async fn sync_table_indexes(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    indexes: &[IndexMeta],
) -> Result<()> {
    if indexes.is_empty() {
        return Ok(());
    }
    ensure!(
        conn.get_database_backend() == DatabaseBackend::Postgres,
        "索引元数据仅支持 PostgreSQL"
    );
    for index in indexes {
        let sql = format!(
            "SELECT t.relname, i.indisunique, i.indisvalid, i.indisprimary, \
             (i.indpred IS NULL), (i.indexprs IS NULL), (i.indnatts = i.indnkeyatts), \
             ARRAY(SELECT CASE WHEN a.attname IS NULL \
                   THEN btrim(regexp_replace(pg_get_indexdef(i.indexrelid, k.ord::int, true), ' (ASC|DESC)$', '', 'i')) \
                   ELSE a.attname::text END \
                   FROM unnest(i.indkey) WITH ORDINALITY k(attnum, ord) \
                   LEFT JOIN pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=k.attnum \
                   WHERE k.ord<=i.indnkeyatts ORDER BY k.ord), \
             ARRAY(SELECT ((opt & 1)::int) FROM unnest(i.indoption) WITH ORDINALITY k(opt, ord) \
                   WHERE k.ord<=i.indnkeyatts ORDER BY k.ord), \
             pg_get_expr(i.indpred, i.indrelid) \
             FROM pg_index i JOIN pg_class idx ON idx.oid=i.indexrelid \
             JOIN pg_namespace n ON n.oid=idx.relnamespace JOIN pg_class t ON t.oid=i.indrelid \
             WHERE n.nspname='{}' AND idx.relname='{}'",
            quote_text(schema),
            quote_text(index.name)
        );
        let Some(row) = conn
            .query_one_raw(Statement::from_string(conn.get_database_backend(), sql))
            .await?
        else {
            let create_sql = build_index_create(schema, table, index);
            exec(conn, &create_sql).await?;
            tracing::info!("{schema}.{table}: created index {}", index.name);
            continue;
        };
        let owner: String = row.try_get_by_index(0)?;
        let actual_unique: bool = row.try_get_by_index(1)?;
        let valid: bool = row.try_get_by_index(2)?;
        let primary: bool = row.try_get_by_index(3)?;
        let actual_predicate: Option<String> = row.try_get_by_index(9)?;
        let no_expressions: bool = row.try_get_by_index(5)?;
        let no_included_columns: bool = row.try_get_by_index(6)?;
        let expression_index = index
            .columns
            .iter()
            .any(|column| column.expression.is_some());
        // 谓词只做「归一化后等价」判断：pg_get_expr 会补全类型转换和括号，字面串永远不相等。
        let predicate_matches = match (index.predicate, actual_predicate.as_deref()) {
            (None, None) => true,
            (Some(expected), Some(actual)) => {
                normalize_predicate(expected) == normalize_predicate(actual)
            }
            _ => false,
        };
        let shape_valid = predicate_matches
            && no_included_columns
            && if expression_index {
                !no_expressions
            } else {
                no_expressions
            };
        let actual_columns: Vec<String> = row.try_get_by_index(7)?;
        let actual_directions: Vec<i32> = row.try_get_by_index(8)?;
        let expected_columns: Vec<_> = index
            .columns
            .iter()
            .map(|column| column.expression.unwrap_or(column.name))
            .collect();
        let expected_directions: Vec<_> = index
            .columns
            .iter()
            .map(|column| i32::from(column.descending))
            .collect();
        ensure!(
            owner == table,
            "{schema}: 索引 {} 属于 {owner}，不属于 {table}",
            index.name
        );
        let definition_matches = valid
            && !primary
            && shape_valid
            && actual_unique == index.unique
            && actual_columns == expected_columns
            && actual_directions == expected_directions;
        if definition_matches {
            continue;
        }
        tracing::warn!(
            "{schema}.{table}: 索引 {} 定义不一致，自动重建：实际 unique={}, columns={:?}, directions={:?}, predicate={:?}, valid={}, primary={}, shape_valid={}；期望 unique={}, columns={:?}, directions={:?}, predicate={:?}",
            index.name,
            actual_unique,
            actual_columns,
            actual_directions,
            actual_predicate,
            valid,
            primary,
            shape_valid,
            index.unique,
            expected_columns,
            expected_directions,
            index.predicate
        );
        exec(
            conn,
            &format!("DROP INDEX IF EXISTS {}", qualified(schema, &index.name)),
        )
        .await?;
        let create_sql = build_index_create(schema, table, index);
        exec(conn, &create_sql).await?;
        tracing::info!("{schema}.{table}: rebuilt index {}", index.name);
    }
    Ok(())
}

/// 归一化索引谓词，便于与 `pg_get_expr` 的规范化输出比较：
/// 去掉空白与括号、去掉 `::text` 这类类型转换后缀、统一小写。
fn normalize_predicate(value: &str) -> String {
    let chars: Vec<char> = value.to_lowercase().chars().collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() || ch == '(' || ch == ')' {
            i += 1;
            continue;
        }
        if ch == ':' && chars.get(i + 1) == Some(&':') {
            // 跳过 `::type`，允许 `character varying` 这类带空格的类型名。
            i += 2;
            while i < chars.len() {
                let next = chars[i];
                if next.is_alphanumeric() || next == '_' {
                    i += 1;
                    continue;
                }
                // 类型名允许一个内部空格（后面仍跟类型名片段时）
                if next == ' ' && chars.get(i + 1).is_some_and(|c| c.is_alphabetic()) {
                    i += 1;
                    continue;
                }
                break;
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn columns(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| quote_ident(value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn delete_action_code(action: ForeignKeyAction) -> &'static str {
    match action {
        ForeignKeyAction::NoAction => "a",
        ForeignKeyAction::Restrict => "r",
        ForeignKeyAction::Cascade => "c",
        ForeignKeyAction::SetNull => "n",
        ForeignKeyAction::SetDefault => "d",
    }
}

pub async fn sync_table_foreign_keys(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    foreign_keys: &[ForeignKeyMeta],
) -> Result<()> {
    ensure!(
        conn.get_database_backend() == DatabaseBackend::Postgres,
        "外键元数据仅支持 PostgreSQL"
    );
    for foreign_key in foreign_keys {
        let referenced = qualified(schema, foreign_key.referenced_table);
        let row = conn
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "SELECT contype::text, confrelid = to_regclass($2), \
                 ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY k(attnum, ord) \
                       JOIN pg_attribute a ON a.attrelid=c.conrelid AND a.attnum=k.attnum ORDER BY k.ord), \
                 ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY k(attnum, ord) \
                       JOIN pg_attribute a ON a.attrelid=c.confrelid AND a.attnum=k.attnum ORDER BY k.ord), \
                 c.confdeltype::text FROM pg_constraint c \
                 WHERE c.conrelid=$1::regclass AND c.conname=$3",
                vec![
                    Value::from(qualified(schema, table)),
                    Value::from(referenced.clone()),
                    Value::from(foreign_key.name),
                ],
            ))
            .await?;
        if let Some(row) = row {
            let kind: String = row.try_get_by_index(0)?;
            let same_target: bool = row.try_get_by_index(1)?;
            let actual_columns: Vec<String> = row.try_get_by_index(2)?;
            let actual_referenced: Vec<String> = row.try_get_by_index(3)?;
            let actual_action: String = row.try_get_by_index(4)?;
            let expected_columns: Vec<_> = foreign_key
                .columns
                .iter()
                .map(|value| (*value).to_string())
                .collect();
            let expected_referenced: Vec<_> = foreign_key
                .referenced_columns
                .iter()
                .map(|value| (*value).to_string())
                .collect();
            ensure!(
                kind == "f"
                    && same_target
                    && actual_columns == expected_columns
                    && actual_referenced == expected_referenced
                    && actual_action == delete_action_code(foreign_key.on_delete),
                "{schema}.{table}: 外键 {} 定义冲突",
                foreign_key.name
            );
            continue;
        }
        exec(
            conn,
            &format!(
                "ALTER TABLE {} ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {} ({}) ON DELETE {}",
                qualified(schema, table),
                quote_ident(foreign_key.name),
                columns(foreign_key.columns),
                referenced,
                columns(foreign_key.referenced_columns),
                foreign_key.on_delete.as_str()
            ),
        )
        .await?;
    }
    Ok(())
}

pub async fn sync_table_checks(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    checks: &[CheckMeta],
) -> Result<()> {
    ensure!(
        conn.get_database_backend() == DatabaseBackend::Postgres,
        "检查约束元数据仅支持 PostgreSQL"
    );
    drop_stale_table_checks(conn, schema, table, checks).await?;
    for check in checks {
        let row = conn
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "SELECT contype::text FROM pg_constraint WHERE conrelid=$1::regclass AND conname=$2",
                vec![Value::from(qualified(schema, table)), Value::from(check.name)],
            ))
            .await?;
        if let Some(row) = row {
            let kind: String = row.try_get_by_index(0)?;
            ensure!(kind == "c", "{schema}.{table}: {} 不是检查约束", check.name);
            continue;
        }
        exec(
            conn,
            &format!(
                "ALTER TABLE {} ADD CONSTRAINT {} CHECK ({})",
                qualified(schema, table),
                quote_ident(check.name),
                check.expression
            ),
        )
        .await?;
    }
    Ok(())
}

/// 删除实体已不再声明的历史检查约束（约定前缀 `ck_<table>_`）。
///
/// 约束由实体 `CHECKS` 驱动：从实体里删掉一条，库里的旧约束也要跟着消失，
/// 否则字段被放宽后旧约束仍会拒绝写入（例如设备类型白名单）。
async fn drop_stale_table_checks(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    checks: &[CheckMeta],
) -> Result<()> {
    let declared: HashSet<&str> = checks.iter().map(|check| check.name).collect();
    let prefix = format!("ck_{table}_");
    let rows = conn
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT conname::text FROM pg_constraint \
             WHERE conrelid=$1::regclass AND contype='c' AND conname LIKE $2",
            vec![
                Value::from(qualified(schema, table)),
                Value::from(format!("{}%", quote_text(&prefix))),
            ],
        ))
        .await?;
    for row in rows {
        let name: String = row.try_get_by_index(0)?;
        if declared.contains(name.as_str()) {
            continue;
        }
        tracing::info!("{schema}.{table}: 删除已弃用的检查约束 {name}");
        exec(
            conn,
            &format!(
                "ALTER TABLE {} DROP CONSTRAINT IF EXISTS {}",
                qualified(schema, table),
                quote_ident(&name)
            ),
        )
        .await?;
    }
    Ok(())
}

/// 删除旧版本按约定命名安装的分区键触发器；新版本由实体 ActiveModel 钩子拦截更新。
pub async fn remove_legacy_partition_key_trigger(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    column: &str,
) -> Result<()> {
    exec(
        conn,
        &format!(
            "DROP TRIGGER IF EXISTS {} ON {}",
            quote_ident(&format!("trg_{table}_immutable_{column}")),
            qualified(schema, table)
        ),
    )
    .await?;
    Ok(())
}

#[derive(Debug)]
struct PartitionSpec {
    child: String,
    expected_bound: String,
}

fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).expect("每月 1 日合法")
}

fn next_month(date: NaiveDate) -> NaiveDate {
    let year = date.year() + i32::from(date.month() == 12);
    let month = if date.month() == 12 {
        1
    } else {
        date.month() + 1
    };
    NaiveDate::from_ymd_opt(year, month, 1).expect("下一月 1 日合法")
}

fn range_bounds(strategy: PartitionStrategy, date: NaiveDate) -> (NaiveDate, NaiveDate, String) {
    match strategy {
        PartitionStrategy::RangeDay => {
            let next = date.succ_opt().expect("日期 successors 不溢出");
            (date, next, date.format("%Y%m%d").to_string())
        }
        PartitionStrategy::RangeMonth => {
            let start = month_start(date);
            let next = next_month(start);
            (start, next, start.format("%Y%m").to_string())
        }
        PartitionStrategy::RangeYear => {
            let start = NaiveDate::from_ymd_opt(date.year(), 1, 1).expect("每年 1 月 1 日合法");
            let next =
                NaiveDate::from_ymd_opt(start.year() + 1, 1, 1).expect("下一年 1 月 1 日合法");
            (start, next, start.format("%Y").to_string())
        }
        _ => unreachable!("RANGE 策略由调用方保证"),
    }
}

fn range_spec(table: &str, strategy: PartitionStrategy, date: NaiveDate) -> PartitionSpec {
    let (from, to, suffix) = range_bounds(strategy, date);
    PartitionSpec {
        child: format!("{table}_{suffix}"),
        expected_bound: format!(
            "FOR VALUES FROM ('{}') TO ('{}')",
            from.format("%Y-%m-%d"),
            to.format("%Y-%m-%d")
        ),
    }
}

fn partition_specs(table: &str, metadata: PartitionMeta, now: NaiveDateTime) -> Vec<PartitionSpec> {
    match metadata.strategy {
        PartitionStrategy::RangeDay
        | PartitionStrategy::RangeMonth
        | PartitionStrategy::RangeYear => {
            let date = now.date();
            let next = match metadata.strategy {
                PartitionStrategy::RangeDay => date.succ_opt(),
                PartitionStrategy::RangeMonth => Some(next_month(date)),
                PartitionStrategy::RangeYear => NaiveDate::from_ymd_opt(date.year() + 1, 1, 1),
                PartitionStrategy::Hash | PartitionStrategy::List => {
                    unreachable!("外层已匹配 RANGE 策略")
                }
            }
            .expect("下一周期不溢出");
            vec![
                range_spec(table, metadata.strategy, date),
                range_spec(table, metadata.strategy, next),
            ]
        }
        PartitionStrategy::Hash => {
            let buckets = metadata.buckets.expect("宏已校验 HASH buckets");
            (0..buckets)
                .map(|remainder| PartitionSpec {
                    child: format!("{table}_p{remainder}"),
                    expected_bound: format!(
                        "FOR VALUES WITH (MODULUS {buckets}, REMAINDER {remainder})"
                    ),
                })
                .collect()
        }
        PartitionStrategy::List => (0..metadata.values.len())
            .map(|index| PartitionSpec {
                child: format!("{table}_p{index}"),
                expected_bound: format!(
                    "FOR VALUES IN ('{}')",
                    metadata.values[index].replace('\'', "''")
                ),
            })
            .collect(),
    }
}

fn normalize_partition_key(value: &str) -> String {
    let mut normalized = String::new();
    let mut quoted = false;
    for ch in value.chars() {
        if ch == '"' {
            quoted = !quoted;
        } else if quoted {
            normalized.push(ch);
        } else if !ch.is_whitespace() {
            normalized.extend(ch.to_lowercase());
        }
    }
    normalized
}

async fn validate_partition_key(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    metadata: PartitionMeta,
) -> Result<()> {
    let actual = scalar_string(
        conn,
        &format!(
            "SELECT pg_get_partkeydef(c.oid) FROM pg_partitioned_table pt \
             JOIN pg_class c ON c.oid=pt.partrelid JOIN pg_namespace n ON n.oid=c.relnamespace \
             WHERE n.nspname='{}' AND c.relname='{}'",
            quote_text(schema),
            quote_text(table)
        ),
    )
    .await?
    .ok_or_else(|| anyhow::anyhow!("{schema}.{table}: 不是 PostgreSQL 分区表"))?;
    let method = match metadata.strategy {
        PartitionStrategy::RangeDay
        | PartitionStrategy::RangeMonth
        | PartitionStrategy::RangeYear => "RANGE",
        PartitionStrategy::Hash => "HASH",
        PartitionStrategy::List => "LIST",
    };
    let expected = format!("{method}({})", quote_ident(metadata.column));
    ensure!(
        normalize_partition_key(&actual) == normalize_partition_key(&expected),
        "{schema}.{table}: 实际分区定义为 {actual}，元数据期望 {expected}"
    );
    Ok(())
}

/// 校验存量分区表的键、策略、粒度/桶数/列表值与元数据一致。
pub async fn validate_table_partition(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    metadata: PartitionMeta,
) -> Result<()> {
    validate_partition_key(conn, schema, table, metadata).await?;
    let rows = conn
        .query_all_raw(Statement::from_string(
            conn.get_database_backend(),
            format!(
                "SELECT c.relname, pg_get_expr(c.relpartbound, c.oid)::text FROM pg_inherits i \
                 JOIN pg_class c ON c.oid=i.inhrelid JOIN pg_class p ON p.oid=i.inhparent \
                 JOIN pg_namespace n ON n.oid=p.relnamespace \
                 WHERE n.nspname='{}' AND p.relname='{}'",
                quote_text(schema),
                quote_text(table)
            ),
        ))
        .await?;
    let expected_non_range = (!metadata.strategy.is_range())
        .then(|| partition_specs(table, metadata, chrono::Utc::now().naive_utc()));
    for row in rows {
        let child: String = row.try_get_by_index(0)?;
        let actual: String = row.try_get_by_index(1)?;
        let matches = if metadata.strategy.is_range() {
            parse_range_bound(&actual).is_some_and(|(from, to)| {
                match (parse_range_date(&from), parse_range_date(&to)) {
                    (Some(from), Some(to)) => {
                        let expected = range_bounds(metadata.strategy, from);
                        expected.0 == from && expected.1 == to
                    }
                    _ => false,
                }
            })
        } else {
            expected_non_range.as_ref().is_some_and(|specs| {
                specs
                    .iter()
                    .any(|spec| normalize_bound(&actual) == normalize_bound(&spec.expected_bound))
            })
        };
        ensure!(
            matches,
            "{schema}.{table}: 子分区 {child} 边界 {actual} 与元数据策略 {:?} 不一致",
            metadata.strategy
        );
    }
    Ok(())
}

async fn child_bound(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    child: &str,
) -> Result<Option<String>> {
    scalar_string(
        conn,
        &format!(
            "SELECT pg_get_expr(c.relpartbound, c.oid) FROM pg_inherits i \
             JOIN pg_class c ON c.oid=i.inhrelid JOIN pg_class p ON p.oid=i.inhparent \
             JOIN pg_namespace n ON n.oid=p.relnamespace \
             WHERE n.nspname='{}' AND p.relname='{}' AND c.relname='{}'",
            quote_text(schema),
            quote_text(table),
            quote_text(child)
        ),
    )
    .await
}

async fn ensure_child(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    spec: &PartitionSpec,
) -> Result<bool> {
    if let Some(actual) = child_bound(conn, schema, table, &spec.child).await? {
        ensure!(
            normalize_bound(&actual) == normalize_bound(&spec.expected_bound),
            "{schema}.{table}: 子分区 {} 边界冲突：实际 {actual}，期望 {}",
            spec.child,
            spec.expected_bound
        );
        return Ok(false);
    }
    ensure!(
        !table_exists(conn, schema, &spec.child).await?,
        "{schema}.{}: 已存在同名普通表，不能作为 {} 的分区",
        spec.child,
        table
    );
    let mut statement = Table::create()
        .table((Alias::new(schema), Alias::new(&spec.child)))
        .partition_of((Alias::new(schema), Alias::new(table)))
        .if_not_exists()
        .to_owned();
    match spec.expected_bound.as_str() {
        bound if bound.starts_with("FOR VALUES FROM") => {
            let (from, to) = parse_range_bound(bound).expect("内部生成的 RANGE 边界合法");
            statement.values_from_to([from], [to]);
        }
        bound if bound.starts_with("FOR VALUES WITH") => {
            let (modulus, remainder) = parse_hash_bound(bound).expect("内部生成的 HASH 边界合法");
            statement.values_with(modulus, remainder);
        }
        bound if bound.starts_with("FOR VALUES IN") => {
            let value = parse_list_bound(bound).expect("内部生成的 LIST 边界合法");
            statement.values_in([value]);
        }
        _ => unreachable!("内部生成的分区边界类型"),
    }
    exec(conn, &statement.to_string(PostgresQueryBuilder)).await?;
    Ok(true)
}

fn normalize_bound(value: &str) -> String {
    if value.starts_with("FOR VALUES FROM") {
        if let Some((from, to)) = parse_range_bound(value) {
            return format!(
                "FORVALUESFROM('{}')TO('{}')",
                normalize_range_literal(&from),
                normalize_range_literal(&to)
            );
        }
    }
    let mut normalized = String::new();
    let mut quoted = false;
    for ch in value.chars() {
        if ch == '\'' {
            quoted = !quoted;
            normalized.push(ch);
        } else if quoted {
            normalized.push(ch);
        } else if !ch.is_whitespace() {
            normalized.extend(ch.to_uppercase());
        }
    }
    normalized
}

fn parse_range_date(value: &str) -> Option<NaiveDate> {
    let expanded_offset = (value.len() >= 3
        && matches!(value.as_bytes()[value.len() - 3], b'+' | b'-')
        && value[value.len() - 2..].parse::<u8>().is_ok())
    .then(|| format!("{value}:00"));
    let value = expanded_offset.as_deref().unwrap_or(value);
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|date| date.date())
        })
        .or_else(|| {
            NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|date| date.date())
        })
        .or_else(|| {
            DateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%:z")
                .ok()
                .map(|date| date.date_naive())
        })
        .or_else(|| {
            DateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%z")
                .ok()
                .map(|date| date.date_naive())
        })
        .or_else(|| {
            DateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f%:z")
                .ok()
                .map(|date| date.date_naive())
        })
        .or_else(|| {
            DateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f%z")
                .ok()
                .map(|date| date.date_naive())
        })
}

fn normalize_range_literal(value: &str) -> String {
    parse_range_date(value)
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| value.to_string())
}

fn parse_range_bound(bound: &str) -> Option<(String, String)> {
    let values = bound
        .strip_prefix("FOR VALUES FROM (")
        .and_then(|value| value.strip_suffix(')'))?;
    let (from, to) = values.split_once(") TO (")?;
    Some((unquote_sql(from)?, unquote_sql(to)?))
}

fn parse_hash_bound(bound: &str) -> Option<(u32, u32)> {
    let values = bound
        .strip_prefix("FOR VALUES WITH (MODULUS ")?
        .strip_suffix(')')?;
    let (modulus, remainder) = values.split_once(", REMAINDER ")?;
    Some((modulus.parse().ok()?, remainder.parse().ok()?))
}

fn parse_list_bound(bound: &str) -> Option<String> {
    unquote_sql(bound.strip_prefix("FOR VALUES IN (")?.strip_suffix(')')?)
}

fn unquote_sql(value: &str) -> Option<String> {
    let value = value.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(value.replace("''", "'"))
}

fn period_start_from_child(
    table: &str,
    strategy: PartitionStrategy,
    child: &str,
) -> Option<NaiveDate> {
    let suffix = child.strip_prefix(&format!("{table}_"))?;
    match strategy {
        PartitionStrategy::RangeDay => NaiveDate::parse_from_str(suffix, "%Y%m%d").ok(),
        PartitionStrategy::RangeMonth => {
            NaiveDate::parse_from_str(&format!("{suffix}01"), "%Y%m%d").ok()
        }
        PartitionStrategy::RangeYear => {
            NaiveDate::parse_from_str(&format!("{suffix}0101"), "%Y%m%d").ok()
        }
        _ => None,
    }
}

async fn drop_expired(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    metadata: PartitionMeta,
    now: NaiveDateTime,
) -> Result<usize> {
    let Some(retention) = metadata.retention_days.filter(|days| *days > 0) else {
        return Ok(0);
    };
    if !metadata.strategy.is_range() {
        return Ok(0);
    }
    let cutoff = now.date() - Duration::days(i64::from(retention));
    let rows = conn
        .query_all_raw(Statement::from_string(
            conn.get_database_backend(),
            format!(
                "SELECT c.relname FROM pg_inherits i JOIN pg_class c ON c.oid=i.inhrelid \
                 JOIN pg_class p ON p.oid=i.inhparent JOIN pg_namespace n ON n.oid=p.relnamespace \
                 WHERE n.nspname='{}' AND p.relname='{}'",
                quote_text(schema),
                quote_text(table)
            ),
        ))
        .await?;
    let mut names = HashSet::new();
    let mut dropped = 0;
    for row in rows {
        let name: String = row.try_get_by_index(0)?;
        if names.insert(name.clone())
            && period_start_from_child(table, metadata.strategy, &name)
                .is_some_and(|date| date < cutoff)
        {
            exec(
                conn,
                &format!("DROP TABLE IF EXISTS {}", qualified(schema, &name)),
            )
            .await?;
            dropped += 1;
        }
    }
    Ok(dropped)
}

/// 校验并维护一张已声明的分区表；普通表直接跳过。
pub async fn maintain_table_partition(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    metadata: PartitionMeta,
    cleanup: bool,
) -> Result<PartitionMaintenance> {
    if !table_exists(conn, schema, table).await?
        || !is_partitioned_table(conn, schema, table).await?
    {
        return Ok(PartitionMaintenance::default());
    }
    validate_table_partition(conn, schema, table, metadata).await?;
    let now = chrono::Utc::now().naive_utc();
    let mut result = PartitionMaintenance::default();
    for spec in partition_specs(table, metadata, now) {
        if ensure_child(conn, schema, table, &spec).await? {
            result.ensured += 1;
        }
    }
    if cleanup {
        result.dropped = drop_expired(conn, schema, table, metadata, now).await?;
    }
    Ok(result)
}

/// 写入前确保当前周期分区；HASH/LIST 会确保全部逻辑分区。
pub async fn ensure_current_partition(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    metadata: PartitionMeta,
    now: NaiveDateTime,
) -> Result<()> {
    if !table_exists(conn, schema, table).await?
        || !is_partitioned_table(conn, schema, table).await?
    {
        return Ok(());
    }
    validate_partition_key(conn, schema, table, metadata).await?;
    let specs = if metadata.strategy.is_range() {
        vec![range_spec(table, metadata.strategy, now.date())]
    } else {
        partition_specs(table, metadata, now)
    };
    for spec in specs {
        ensure_child(conn, schema, table, &spec).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::modules::base::audit::models::platform_login_log;
    use crate::shared::table_meta::PartitionStrategy;

    fn day_metadata() -> PartitionMeta {
        PartitionMeta {
            column: "created_at",
            strategy: PartitionStrategy::RangeDay,
            retention_days: Some(30),
            buckets: None,
            values: &[],
        }
    }

    #[test]
    fn partitioned_ddl_contains_composite_primary_key_and_strategy() {
        let sql = build_partitioned_create::<platform_login_log::Entity>(
            "public",
            "platform_login_logs",
            day_metadata(),
        )
        .unwrap();
        assert!(
            sql.contains("PRIMARY KEY (\"id\", \"created_at\")"),
            "{sql}"
        );
        assert!(sql.contains("PARTITION BY RANGE (\"created_at\")"), "{sql}");

        for (strategy, clause) in [
            (
                PartitionStrategy::Hash,
                "PARTITION BY HASH (\"created_at\")",
            ),
            (
                PartitionStrategy::List,
                "PARTITION BY LIST (\"created_at\")",
            ),
        ] {
            let sql = build_partitioned_create::<platform_login_log::Entity>(
                "public",
                "platform_login_logs",
                PartitionMeta {
                    strategy,
                    ..day_metadata()
                },
            )
            .unwrap();
            assert!(sql.contains(clause), "{sql}");
        }
    }

    #[test]
    fn index_sql_preserves_schema_order_uniqueness_and_direction() {
        let index = IndexMeta {
            name: "idx_fixture",
            unique: true,
            predicate: None,
            columns: &[
                crate::shared::table_meta::IndexColumnMeta {
                    name: "account",
                    descending: false,
                    expression: None,
                },
                crate::shared::table_meta::IndexColumnMeta {
                    name: "created_at",
                    descending: true,
                    expression: None,
                },
            ],
        };
        assert_eq!(
            build_index_create("public", "login_logs", &index),
            "CREATE UNIQUE INDEX IF NOT EXISTS \"idx_fixture\" ON \"public\".\"login_logs\" (\"account\" ASC, \"created_at\" DESC)"
        );
    }

    #[test]
    fn partial_index_sql_appends_predicate_and_matches_server_normalization() {
        let index = IndexMeta {
            name: "files_alive",
            unique: false,
            predicate: Some("status <> 'deleted'"),
            columns: &[
                crate::shared::table_meta::IndexColumnMeta {
                    name: "owner_id",
                    descending: false,
                    expression: None,
                },
                crate::shared::table_meta::IndexColumnMeta {
                    name: "created_at",
                    descending: true,
                    expression: None,
                },
            ],
        };
        assert_eq!(
            build_index_create("public", "files", &index),
            "CREATE INDEX IF NOT EXISTS \"files_alive\" ON \"public\".\"files\" (\"owner_id\" ASC, \"created_at\" DESC) WHERE status <> 'deleted'"
        );
        // pg_get_expr 会补括号和类型转换，归一化后必须与声明值一致，否则启动校验会误判冲突。
        assert_eq!(
            normalize_predicate("status <> 'deleted'"),
            normalize_predicate("(status <> 'deleted'::text)")
        );
        assert_ne!(
            normalize_predicate("status <> 'deleted'"),
            normalize_predicate("(status = 'completed'::text)")
        );
        assert_eq!(
            normalize_predicate("status <> 'deleted'::character varying"),
            normalize_predicate("status<>'deleted'")
        );
    }

    #[test]
    fn expression_index_sql_supports_coalesce_uniqueness() {
        let index = IndexMeta {
            name: "uq_settings_owner",
            unique: true,
            predicate: None,
            columns: &[
                crate::shared::table_meta::IndexColumnMeta {
                    name: "scope",
                    descending: false,
                    expression: None,
                },
                crate::shared::table_meta::IndexColumnMeta {
                    name: "COALESCE(owner_id, 0::bigint)",
                    descending: false,
                    expression: Some("COALESCE(owner_id, 0::bigint)"),
                },
            ],
        };
        assert_eq!(
            build_index_create("public", "system_settings", &index),
            "CREATE UNIQUE INDEX IF NOT EXISTS \"uq_settings_owner\" ON \"public\".\"system_settings\" (\"scope\" ASC, COALESCE(owner_id, 0::bigint) ASC)"
        );
    }

    #[test]
    fn range_boundaries_are_half_open_for_every_granularity() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let day = range_spec("logs", PartitionStrategy::RangeDay, date);
        assert_eq!(day.child, "logs_20261126");
        assert_eq!(
            day.expected_bound,
            "FOR VALUES FROM ('2026-11-26') TO ('2026-11-27')"
        );
        let month = range_spec("logs", PartitionStrategy::RangeMonth, date);
        assert_eq!(
            month.expected_bound,
            "FOR VALUES FROM ('2026-11-01') TO ('2026-12-01')"
        );
        let year = range_spec("logs", PartitionStrategy::RangeYear, date);
        assert_eq!(
            year.expected_bound,
            "FOR VALUES FROM ('2026-01-01') TO ('2027-01-01')"
        );
    }

    #[test]
    fn hash_and_list_child_definitions_match_postgresql_syntax() {
        let now = NaiveDate::from_ymd_opt(2026, 11, 26)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let hash = partition_specs(
            "logs",
            PartitionMeta {
                column: "account",
                strategy: PartitionStrategy::Hash,
                buckets: Some(2),
                ..day_metadata()
            },
            now,
        );
        assert_eq!(
            hash[1].expected_bound,
            "FOR VALUES WITH (MODULUS 2, REMAINDER 1)"
        );
        let list = partition_specs(
            "logs",
            PartitionMeta {
                column: "status",
                strategy: PartitionStrategy::List,
                values: &["pending"],
                ..day_metadata()
            },
            now,
        );
        assert_eq!(list[0].expected_bound, "FOR VALUES IN ('pending')");
    }

    #[test]
    fn definition_normalization_preserves_identifier_and_list_value_semantics() {
        assert_eq!(
            normalize_partition_key("RANGE (created_at)"),
            normalize_partition_key("range (\"created_at\")")
        );
        assert_ne!(
            normalize_partition_key("RANGE (\"CreatedAt\")"),
            normalize_partition_key("RANGE (createdat)")
        );
        assert_eq!(
            normalize_bound("FOR VALUES IN ('pending')"),
            normalize_bound("FOR  VALUES  IN ('pending')")
        );
        assert_eq!(
            normalize_bound("FOR VALUES WITH (MODULUS 2, REMAINDER 0)"),
            normalize_bound("FOR VALUES WITH (modulus 2, remainder 0)")
        );
        assert_ne!(
            normalize_bound("FOR VALUES IN ('Pending')"),
            normalize_bound("FOR VALUES IN ('pending')")
        );
        assert_ne!(
            normalize_bound("FOR VALUES IN ('pending state')"),
            normalize_bound("FOR VALUES IN ('pendingstate')")
        );
        assert_eq!(
            normalize_bound("FOR VALUES FROM ('2026-11-27') TO ('2026-11-28')"),
            normalize_bound("FOR VALUES FROM ('2026-11-27 00:00:00') TO ('2026-11-28 00:00:00')")
        );
        assert_eq!(
            normalize_bound("FOR VALUES FROM ('2026-11-27') TO ('2026-11-28')"),
            normalize_bound(
                "FOR VALUES FROM ('2026-11-27 00:00:00+00') TO ('2026-11-28 00:00:00+00')"
            )
        );
    }

    #[test]
    fn ordinary_table_ddl_does_not_contain_partition_clause() {
        let mut statement = sea_orm::Schema::new(DatabaseBackend::Postgres)
            .create_table_from_entity(platform_login_log::Entity);
        statement.if_not_exists();
        let sql = statement.to_string(PostgresQueryBuilder);
        assert!(!sql.contains("PARTITION BY"));
    }

    struct PgFixture {
        conn: sea_orm::DatabaseConnection,
        schema: String,
    }

    impl PgFixture {
        async fn new() -> Result<Self> {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let url = std::env::var("TEST_DATABASE_URL")
                .map_err(|_| anyhow::anyhow!("TEST_DATABASE_URL 未设置"))?;
            let schema = format!(
                "partition_meta_{}_{}_{}",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let conn = sea_orm::Database::connect(&url).await?;
            exec(&conn, &format!("CREATE SCHEMA {}", quote_ident(&schema))).await?;
            Ok(Self { conn, schema })
        }

        async fn cleanup(&self) -> Result<()> {
            exec(
                &self.conn,
                &format!("DROP SCHEMA {} CASCADE", quote_ident(&self.schema)),
            )
            .await
        }
    }

    async fn create_partitioned_fixture(
        fixture: &PgFixture,
        table: &str,
        metadata: PartitionMeta,
    ) -> Result<()> {
        let sql = build_partitioned_create::<platform_login_log::Entity>(
            &fixture.schema,
            table,
            metadata,
        )?;
        exec(&fixture.conn, &sql).await
    }

    async fn child_count(fixture: &PgFixture, table: &str) -> Result<i64> {
        let row = fixture
            .conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                format!(
                    "SELECT count(*)::bigint FROM pg_inherits i JOIN pg_class p ON p.oid=i.inhparent \
                     JOIN pg_namespace n ON n.oid=p.relnamespace \
                     WHERE n.nspname='{}' AND p.relname='{}'",
                    quote_text(&fixture.schema),
                    quote_text(table)
                ),
            ))
            .await?;
        Ok(row.expect("count row").try_get_by_index(0)?)
    }

    #[tokio::test]
    #[ignore = "真实 PostgreSQL 验收：设置 TEST_DATABASE_URL 后运行 --ignored"]
    async fn postgres_all_partition_strategies_route_rows_and_are_idempotent() -> Result<()> {
        let fixture = PgFixture::new().await?;
        let now = chrono::Utc::now().naive_utc();
        let cases = [
            ("day_logs", day_metadata()),
            (
                "month_logs",
                PartitionMeta {
                    strategy: PartitionStrategy::RangeMonth,
                    retention_days: None,
                    ..day_metadata()
                },
            ),
            (
                "year_logs",
                PartitionMeta {
                    strategy: PartitionStrategy::RangeYear,
                    retention_days: Some(0),
                    ..day_metadata()
                },
            ),
            (
                "hash_logs",
                PartitionMeta {
                    column: "account",
                    strategy: PartitionStrategy::Hash,
                    retention_days: None,
                    buckets: Some(2),
                    values: &[],
                },
            ),
            (
                "list_logs",
                PartitionMeta {
                    column: "status",
                    strategy: PartitionStrategy::List,
                    retention_days: None,
                    buckets: None,
                    values: &["pending", "success"],
                },
            ),
        ];

        for (table, metadata) in cases {
            create_partitioned_fixture(&fixture, table, metadata).await?;
            let first =
                maintain_table_partition(&fixture.conn, &fixture.schema, table, metadata, true)
                    .await?;
            assert_eq!(first.ensured, 2, "{table}");
            assert_eq!(first.dropped, 0, "{table}");
            let second =
                maintain_table_partition(&fixture.conn, &fixture.schema, table, metadata, true)
                    .await?;
            assert_eq!(second.ensured, 0, "{table}");
            assert_eq!(child_count(&fixture, table).await?, 2, "{table}");

            exec(
                &fixture.conn,
                &format!(
                    "INSERT INTO {} (id, account, status, created_at) \
                     VALUES (1, 'alice', 'pending', '{}')",
                    qualified(&fixture.schema, table),
                    now
                ),
            )
            .await?;
            let routed = scalar_string(
                &fixture.conn,
                &format!(
                    "SELECT tableoid::regclass::text FROM {} WHERE id=1",
                    qualified(&fixture.schema, table)
                ),
            )
            .await?
            .expect("inserted row");
            if metadata.strategy.is_range() {
                let expected = range_spec(table, metadata.strategy, now.date()).child;
                assert!(routed.ends_with(&expected), "{routed} != {expected}");
            } else {
                assert!(!routed.ends_with(&table), "{routed}");
            }
        }
        fixture.cleanup().await
    }

    #[tokio::test]
    #[ignore = "真实 PostgreSQL 验收：设置 TEST_DATABASE_URL 后运行 --ignored"]
    async fn postgres_expression_index_sync_is_idempotent_and_enforces_uniqueness() -> Result<()> {
        let fixture = PgFixture::new().await?;
        let result = async {
            exec(
                &fixture.conn,
                &format!(
                    "CREATE TABLE {}.settings_fixture (scope text, owner_id bigint, category text)",
                    quote_ident(&fixture.schema)
                ),
            )
            .await?;
            let index = IndexMeta {
                name: "uq_settings_fixture_owner",
                unique: true,
                predicate: None,
                columns: &[
                    crate::shared::table_meta::IndexColumnMeta {
                        name: "scope",
                        descending: false,
                        expression: None,
                    },
                    crate::shared::table_meta::IndexColumnMeta {
                        name: "COALESCE(owner_id, 0::bigint)",
                        descending: false,
                        expression: Some("COALESCE(owner_id, 0::bigint)"),
                    },
                    crate::shared::table_meta::IndexColumnMeta {
                        name: "category",
                        descending: false,
                        expression: None,
                    },
                ],
            };
            sync_table_indexes(&fixture.conn, &fixture.schema, "settings_fixture", &[index])
                .await?;
            sync_table_indexes(&fixture.conn, &fixture.schema, "settings_fixture", &[index])
                .await?;
            exec(
                &fixture.conn,
                &format!(
                    "INSERT INTO {}.settings_fixture VALUES ('global', NULL, 'message-push')",
                    quote_ident(&fixture.schema)
                ),
            )
            .await?;
            assert!(exec(
                &fixture.conn,
                &format!(
                    "INSERT INTO {}.settings_fixture VALUES ('global', NULL, 'message-push')",
                    quote_ident(&fixture.schema)
                ),
            )
            .await
            .is_err());
            Ok::<(), anyhow::Error>(())
        }
        .await;
        fixture.cleanup().await?;
        result
    }

    #[tokio::test]
    #[ignore = "真实 PostgreSQL 验收：设置 TEST_DATABASE_URL 后运行 --ignored"]
    async fn postgres_index_sync_checks_conflicts_and_covers_children() -> Result<()> {
        let fixture = PgFixture::new().await?;
        let table = "indexed_logs";
        let metadata = day_metadata();
        create_partitioned_fixture(&fixture, table, metadata).await?;
        maintain_table_partition(&fixture.conn, &fixture.schema, table, metadata, true).await?;
        static COLUMNS: [crate::shared::table_meta::IndexColumnMeta; 1] =
            [crate::shared::table_meta::IndexColumnMeta {
                name: "created_at",
                descending: true,
                expression: None,
            }];
        let index = IndexMeta {
            name: "idx_test_created",
            unique: false,
            predicate: None,
            columns: &COLUMNS,
        };
        sync_table_indexes(&fixture.conn, &fixture.schema, table, &[index]).await?;
        let oid_before = scalar_string(
            &fixture.conn,
            &format!(
                "SELECT i.indexrelid::regclass::text FROM pg_index i \
                 JOIN pg_class idx ON idx.oid=i.indexrelid JOIN pg_namespace n ON n.oid=idx.relnamespace \
                 WHERE n.nspname='{}' AND idx.relname='{}'",
                quote_text(&fixture.schema),
                index.name
            ),
        )
        .await?;
        sync_table_indexes(&fixture.conn, &fixture.schema, table, &[index]).await?;
        let oid_after = scalar_string(
            &fixture.conn,
            &format!(
                "SELECT i.indexrelid::regclass::text FROM pg_index i \
                 JOIN pg_class idx ON idx.oid=i.indexrelid JOIN pg_namespace n ON n.oid=idx.relnamespace \
                 WHERE n.nspname='{}' AND idx.relname='{}'",
                quote_text(&fixture.schema),
                index.name
            ),
        )
        .await?;
        assert_eq!(oid_before, oid_after);

        let child_indexes = scalar_string(
            &fixture.conn,
            &format!(
                "SELECT count(*)::text FROM pg_index i JOIN pg_class c ON c.oid=i.indrelid \
                 JOIN pg_inherits inh ON inh.inhrelid=c.oid JOIN pg_class p ON p.oid=inh.inhparent \
                 JOIN pg_namespace n ON n.oid=p.relnamespace \
                 WHERE n.nspname='{}' AND p.relname='{}' AND i.indisvalid AND NOT i.indisprimary",
                quote_text(&fixture.schema),
                quote_text(table),
            ),
        )
        .await?;
        assert_eq!(child_indexes.as_deref(), Some("2"));

        let future = range_spec(
            table,
            PartitionStrategy::RangeDay,
            NaiveDate::from_ymd_opt(2099, 1, 1).unwrap(),
        );
        ensure_child(&fixture.conn, &fixture.schema, table, &future).await?;
        let child_indexes_after_new_partition = scalar_string(
            &fixture.conn,
            &format!(
                "SELECT count(*)::text FROM pg_index i JOIN pg_class c ON c.oid=i.indrelid \
                 JOIN pg_inherits inh ON inh.inhrelid=c.oid JOIN pg_class p ON p.oid=inh.inhparent \
                 JOIN pg_namespace n ON n.oid=p.relnamespace \
                 WHERE n.nspname='{}' AND p.relname='{}' AND i.indisvalid AND NOT i.indisprimary",
                quote_text(&fixture.schema),
                quote_text(table),
            ),
        )
        .await?;
        assert_eq!(child_indexes_after_new_partition.as_deref(), Some("3"));

        static CONFLICT_COLUMNS: [crate::shared::table_meta::IndexColumnMeta; 1] =
            [crate::shared::table_meta::IndexColumnMeta {
                name: "account",
                descending: false,
                expression: None,
            }];
        let conflict = IndexMeta {
            name: index.name,
            unique: true,
            predicate: None,
            columns: &CONFLICT_COLUMNS,
        };
        assert!(
            sync_table_indexes(&fixture.conn, &fixture.schema, table, &[conflict])
                .await
                .is_err()
        );
        let oid_after_conflict = scalar_string(
            &fixture.conn,
            &format!(
                "SELECT i.indexrelid::regclass::text FROM pg_index i \
                 JOIN pg_class idx ON idx.oid=i.indexrelid JOIN pg_namespace n ON n.oid=idx.relnamespace \
                 WHERE n.nspname='{}' AND idx.relname='{}'",
                quote_text(&fixture.schema),
                index.name
            ),
        )
        .await?;
        assert_eq!(oid_before, oid_after_conflict);

        exec(
            &fixture.conn,
            &format!("DROP INDEX {}", qualified(&fixture.schema, index.name)),
        )
        .await?;
        sync_table_indexes(&fixture.conn, &fixture.schema, table, &[index]).await?;
        fixture.cleanup().await
    }

    #[tokio::test]
    #[ignore = "真实 PostgreSQL 验收：设置 TEST_DATABASE_URL 后运行 --ignored"]
    async fn postgres_ordinary_tables_retention_and_mismatched_definitions() -> Result<()> {
        let fixture = PgFixture::new().await?;
        let mut ordinary = sea_orm::Schema::new(DatabaseBackend::Postgres)
            .create_table_from_entity(platform_login_log::Entity);
        ordinary.table((Alias::new(&fixture.schema), Alias::new("ordinary_logs")));
        exec(&fixture.conn, &ordinary.to_string(PostgresQueryBuilder)).await?;
        exec(
            &fixture.conn,
            &format!(
                "INSERT INTO {} (id, account, status, created_at) \
                 VALUES (1, 'legacy', 'success', '2026-11-26 00:00:00')",
                qualified(&fixture.schema, "ordinary_logs")
            ),
        )
        .await?;
        assert_eq!(
            maintain_table_partition(
                &fixture.conn,
                &fixture.schema,
                "ordinary_logs",
                day_metadata(),
                true,
            )
            .await?,
            PartitionMaintenance::default()
        );
        ensure_current_partition(
            &fixture.conn,
            &fixture.schema,
            "ordinary_logs",
            day_metadata(),
            chrono::Utc::now().naive_utc(),
        )
        .await?;
        let ordinary_rows = scalar_string(
            &fixture.conn,
            &format!(
                "SELECT count(*)::text FROM {} WHERE account='legacy'",
                qualified(&fixture.schema, "ordinary_logs")
            ),
        )
        .await?;
        assert_eq!(ordinary_rows.as_deref(), Some("1"));
        assert!(!is_partitioned_table(&fixture.conn, &fixture.schema, "ordinary_logs").await?);

        for (table, retention) in [("keep_logs", None), ("expire_logs", Some(30))] {
            let metadata = PartitionMeta {
                retention_days: retention,
                ..day_metadata()
            };
            create_partitioned_fixture(&fixture, table, metadata).await?;
            let old = range_spec(
                table,
                PartitionStrategy::RangeDay,
                NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
            );
            ensure_child(&fixture.conn, &fixture.schema, table, &old).await?;
            maintain_table_partition(&fixture.conn, &fixture.schema, table, metadata, true).await?;
            assert_eq!(
                child_count(&fixture, table).await?,
                if retention.is_some() { 2 } else { 3 }
            );
        }

        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} (id bigint NOT NULL, account text NOT NULL, \
                 PRIMARY KEY (id, account)) PARTITION BY RANGE (account)",
                qualified(&fixture.schema, "wrong_key_logs")
            ),
        )
        .await?;
        assert!(validate_table_partition(
            &fixture.conn,
            &fixture.schema,
            "wrong_key_logs",
            day_metadata(),
        )
        .await
        .is_err());

        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} (id bigint NOT NULL, created_at timestamp NOT NULL, \
                 PRIMARY KEY (id, created_at)) PARTITION BY RANGE (created_at)",
                qualified(&fixture.schema, "wrong_granularity_logs")
            ),
        )
        .await?;
        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} PARTITION OF {} \
                 FOR VALUES FROM ('2026-11-01') TO ('2026-12-01')",
                qualified(&fixture.schema, "wrong_granularity_logs_202611"),
                qualified(&fixture.schema, "wrong_granularity_logs")
            ),
        )
        .await?;
        assert!(validate_table_partition(
            &fixture.conn,
            &fixture.schema,
            "wrong_granularity_logs",
            day_metadata(),
        )
        .await
        .is_err());

        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} (id bigint NOT NULL, owner_id bigint NOT NULL, \
                 PRIMARY KEY (id, owner_id)) PARTITION BY HASH (owner_id)",
                qualified(&fixture.schema, "wrong_hash_logs")
            ),
        )
        .await?;
        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} PARTITION OF {} FOR VALUES WITH (MODULUS 4, REMAINDER 0)",
                qualified(&fixture.schema, "wrong_hash_logs_p0"),
                qualified(&fixture.schema, "wrong_hash_logs")
            ),
        )
        .await?;
        assert!(validate_table_partition(
            &fixture.conn,
            &fixture.schema,
            "wrong_hash_logs",
            PartitionMeta {
                column: "owner_id",
                strategy: PartitionStrategy::Hash,
                retention_days: None,
                buckets: Some(2),
                values: &[],
            },
        )
        .await
        .is_err());

        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} (id bigint NOT NULL, status text NOT NULL, \
                 PRIMARY KEY (id, status)) PARTITION BY LIST (status)",
                qualified(&fixture.schema, "wrong_list_logs")
            ),
        )
        .await?;
        exec(
            &fixture.conn,
            &format!(
                "CREATE TABLE {} PARTITION OF {} FOR VALUES IN ('failed')",
                qualified(&fixture.schema, "wrong_list_logs_p0"),
                qualified(&fixture.schema, "wrong_list_logs")
            ),
        )
        .await?;
        assert!(validate_table_partition(
            &fixture.conn,
            &fixture.schema,
            "wrong_list_logs",
            PartitionMeta {
                column: "status",
                strategy: PartitionStrategy::List,
                retention_days: None,
                buckets: None,
                values: &["pending", "success"],
            },
        )
        .await
        .is_err());
        fixture.cleanup().await
    }
}
