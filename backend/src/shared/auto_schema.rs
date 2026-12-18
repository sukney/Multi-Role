//! 实体驱动的自动建表与结构同步。
//!
//! `#[table_meta]` 自动把实体登记到 inventory；平台启动时统一调用本模块，
//! 不再为新增实体维护手写建表清单。

use anyhow::{bail, ensure, Result};
use sea_orm::sea_query::{Alias, ColumnDef, Index, PostgresQueryBuilder, Table};
use sea_orm::{
    ColumnTrait, ColumnType, ConnectionTrait, DatabaseBackend, DatabaseConnection,
    DatabaseTransaction, EntityTrait, Iden, Iterable, PrimaryKeyToColumn, PrimaryKeyTrait,
    Statement, TransactionTrait,
};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use crate::shared::table_meta::TableMeta;
use crate::shared::table_schema;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableSchemaScope {
    Public,
    #[allow(
        dead_code,
        reason = "未声明范围的实体默认使用 Both，当前生产实体均已显式声明范围"
    )]
    Both,
}

impl TableSchemaScope {
    fn applies_to(self, target: SchemaTarget) -> bool {
        // 单 Schema 平台端：Public 与 Both 都只落在 public。
        match target {
            SchemaTarget::Public => matches!(self, Self::Public | Self::Both),
        }
    }
}

pub type EnsureTableFn = for<'a> fn(
    &'a DatabaseTransaction,
    &'a str,
    &'a str,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

#[derive(Clone, Copy, Debug)]
pub struct TableRegistration {
    pub scope: TableSchemaScope,
    pub schema: Option<&'static str>,
    pub table: &'static str,
    pub ensure: EnsureTableFn,
    pub ensure_constraints: EnsureTableFn,
}

inventory::collect!(TableRegistration);

#[derive(Clone, Copy)]
enum SchemaTarget {
    Public,
}

/// 同步 public 中所有已注册实体。
pub async fn ensure_public_schema(conn: &DatabaseConnection) -> Result<()> {
    ensure_postgres(conn)?;
    let txn = conn.begin().await?;
    exec(&txn, "SELECT pg_advisory_xact_lock(852451903)").await?;
    crate::shared::db_integrity::prepare_public_integrity(&txn).await?;
    ensure_scope(&txn, SchemaTarget::Public).await?;
    crate::shared::db_integrity::ensure_public_integrity(&txn).await?;
    txn.commit().await?;
    Ok(())
}

/// 单个实体的同步实现，由 `#[table_meta]` 注册为函数指针。
pub fn ensure_entity_table<'a, E>(
    txn: &'a DatabaseTransaction,
    schema: &'a str,
    table: &'a str,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>
where
    E: EntityTrait + Send,
    E::Model: TableMeta + Send,
    E::Column: Send,
{
    Box::pin(ensure_entity_table_inner::<E>(txn, schema, table))
}

async fn ensure_scope(txn: &DatabaseTransaction, target: SchemaTarget) -> Result<()> {
    let mut registrations = inventory::iter::<TableRegistration>()
        .filter(|registration| registration.scope.applies_to(target))
        .copied()
        .collect::<Vec<_>>();
    registrations.sort_by_key(|registration| registration.table);

    for registration in &registrations {
        let schema = registration.schema.unwrap_or("public");
        ensure!(
            schema == "public",
            "平台实体 {}.{} 声明了非 public Schema: {schema}",
            registration.schema.unwrap_or("public"),
            registration.table
        );
        tracing::info!("Ensuring entity table {schema}.{}", registration.table);
        (registration.ensure)(txn, schema, registration.table).await?;
    }

    // 外键可能引用按名称排序后创建的表，所有实体建表完成后再统一同步约束。
    for registration in &registrations {
        let schema = registration.schema.unwrap_or("public");
        (registration.ensure_constraints)(txn, schema, registration.table).await?;
    }
    Ok(())
}

pub fn ensure_entity_constraints<'a, E>(
    txn: &'a DatabaseTransaction,
    schema: &'a str,
    table: &'a str,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>
where
    E: EntityTrait + Send,
    E::Model: TableMeta + Send,
    E::Column: Send,
{
    Box::pin(ensure_entity_constraints_inner::<E>(txn, schema, table))
}

async fn ensure_entity_constraints_inner<E>(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
) -> Result<()>
where
    E: EntityTrait,
    E::Model: TableMeta,
{
    table_schema::sync_table_foreign_keys(
        conn,
        schema,
        table,
        <E::Model as TableMeta>::FOREIGN_KEYS,
    )
    .await?;
    table_schema::sync_table_checks(conn, schema, table, <E::Model as TableMeta>::CHECKS).await?;
    Ok(())
}

async fn ensure_entity_table_inner<E>(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
) -> Result<()>
where
    E: EntityTrait,
    E::Model: TableMeta,
{
    let backend = conn.get_database_backend();
    ensure!(
        backend == DatabaseBackend::Postgres,
        "{schema}.{table}: 实体自动建表仅支持 PostgreSQL"
    );
    let partition = <E::Model as TableMeta>::PARTITION;
    let exists = table_exists(conn, schema, table).await?;
    let mut partitioned = false;

    if let Some(metadata) = partition {
        if !exists {
            let sql = table_schema::build_partitioned_create::<E>(schema, table, metadata)?;
            exec(conn, &sql).await?;
            partitioned = true;
        } else if table_schema::is_partitioned_table(conn, schema, table).await? {
            table_schema::validate_table_partition(conn, schema, table, metadata).await?;
            partitioned = true;
        } else {
            tracing::warn!(
                "{schema}.{table}: 实体声明了分区，但已有普通表；仅同步结构，不自动迁移数据"
            );
        }
    } else if !exists {
        exec(conn, &build_table_create::<E>(schema, table)?).await?;
    }

    sync_columns::<E>(conn, schema, table).await?;
    apply_comments(
        conn,
        schema,
        table,
        <E::Model as TableMeta>::TABLE_COMMENT,
        <E::Model as TableMeta>::COLUMN_COMMENTS,
    )
    .await?;
    table_schema::sync_table_indexes(conn, schema, table, <E::Model as TableMeta>::INDEXES).await?;

    if partitioned {
        let metadata = partition.expect("已确认分区表");
        table_schema::remove_legacy_partition_key_trigger(conn, schema, table, metadata.column)
            .await?;
        let result =
            table_schema::maintain_table_partition(conn, schema, table, metadata, true).await?;
        tracing::info!(
            "{schema}.{table}: ensured {} partition(s), dropped {} expired partition(s)",
            result.ensured,
            result.dropped
        );
    }
    Ok(())
}

struct ColInfo {
    data_type: String,
    char_max_len: Option<i32>,
    is_nullable: String,
    column_default: Option<String>,
}

async fn sync_columns<E>(conn: &impl ConnectionTrait, schema: &str, table: &str) -> Result<()>
where
    E: EntityTrait,
    E::Model: TableMeta,
{
    let backend = conn.get_database_backend();

    let rows = conn
        .query_all_raw(Statement::from_sql_and_values(
            backend,
            "SELECT column_name, data_type, character_maximum_length, is_nullable, column_default \
             FROM information_schema.columns WHERE table_schema = $1 AND table_name = $2 \
             ORDER BY ordinal_position",
            vec![schema.to_owned().into(), table.to_owned().into()],
        ))
        .await?;
    let mut existing = HashMap::new();
    for row in rows {
        let name: String = row.try_get_by_index(0)?;
        existing.insert(
            name,
            ColInfo {
                data_type: row.try_get_by_index(1)?,
                char_max_len: row.try_get_by_index::<Option<i32>>(2)?,
                is_nullable: row.try_get_by_index(3)?,
                column_default: row.try_get_by_index::<Option<String>>(4)?,
            },
        );
    }

    let mut added = 0usize;
    let mut altered = 0usize;
    let columns = E::Column::iter().collect::<Vec<_>>();
    for column in columns {
        let name = column.to_string();
        let definition = column.def();
        let expected_type =
            resolve_column_db_type::<E::Model>(&name, definition.get_column_type())?;
        let expected_default = matches!(
            definition.get_column_type(),
            ColumnType::DateTime | ColumnType::Timestamp | ColumnType::TimestampWithTimeZone
        )
        .then(|| "CURRENT_TIMESTAMP".to_string());

        match existing.get(&name) {
            None => {
                let column_def = build_entity_column_def::<E>(column, true)?;
                let statement = Table::alter()
                    .table((Alias::new(schema), Alias::new(table)))
                    .add_column(column_def)
                    .to_owned();
                let sql = statement.to_string(PostgresQueryBuilder);
                tracing::info!("{schema}.{table}: adding missing column `{name}`: {sql}");
                conn.execute_raw(Statement::from_string(backend, sql))
                    .await?;
                added += 1;
            }
            Some(info) => {
                if !col_type_equal(&expected_type, info) {
                    let sql = column_type_change_sql(
                        schema,
                        table,
                        &name,
                        &expected_type,
                        &info.data_type,
                    );
                    tracing::info!(
                        "{schema}.{table}: changing column `{name}` type from `{}` to `{expected_type}`: {sql}",
                        info.data_type
                    );
                    conn.execute_raw(Statement::from_string(backend, sql))
                        .await?;
                    altered += 1;
                }

                let wants_not_null = !definition.is_null();
                let is_not_null = info.is_nullable == "NO";
                if wants_not_null != is_not_null {
                    let action = if wants_not_null {
                        "SET NOT NULL"
                    } else {
                        "DROP NOT NULL"
                    };
                    let sql = format!(
                        "ALTER TABLE {} ALTER COLUMN {} {action};",
                        qualified(schema, table),
                        quote_ident(&name)
                    );
                    conn.execute_raw(Statement::from_string(backend, sql))
                        .await?;
                    altered += 1;
                }

                if let Some(default) = expected_default.filter(|_| info.column_default.is_none()) {
                    let sql = format!(
                        "ALTER TABLE {} ALTER COLUMN {} SET DEFAULT {default};",
                        qualified(schema, table),
                        quote_ident(&name)
                    );
                    conn.execute_raw(Statement::from_string(backend, sql))
                        .await?;
                    altered += 1;
                }
            }
        }
    }

    if added > 0 || altered > 0 {
        tracing::info!(
            "{schema}.{table}: synced {} column(s) ({added} added, {altered} altered)",
            added + altered
        );
    }
    Ok(())
}

fn column_type_change_sql(
    schema: &str,
    table: &str,
    column: &str,
    expected: &str,
    actual: &str,
) -> String {
    let column = quote_ident(column);
    let actual = actual.trim().to_ascii_lowercase();
    let using_clause = match (actual.as_str(), expected) {
        // 旧表的无时区时间按 UTC 解释，避免依赖数据库会话时区。
        ("timestamp without time zone" | "timestamp", "timestamp with time zone")
        | ("timestamp with time zone" | "timestamptz", "timestamp without time zone") => {
            format!(" USING {column} AT TIME ZONE 'UTC'")
        }
        (
            "text",
            target @ ("timestamp with time zone"
            | "timestamp without time zone"
            | "bigint"
            | "integer"
            | "smallint"),
        ) => {
            format!(" USING NULLIF(TRIM({column}), '')::{target}")
        }
        _ => String::new(),
    };
    format!(
        "ALTER TABLE {} ALTER COLUMN {} TYPE {expected}{using_clause};",
        qualified(schema, table),
        column
    )
}

fn col_type_equal(expected: &str, info: &ColInfo) -> bool {
    let expected = expected.to_ascii_lowercase();
    let actual = info.data_type.to_ascii_lowercase();
    match (expected.as_str(), actual.as_str()) {
        (expected, actual)
            if expected.starts_with("varchar")
                && matches!(actual, "character varying" | "varchar") =>
        {
            expected
                .trim_start_matches("varchar")
                .trim()
                .strip_prefix('(')
                .and_then(|value| value.strip_suffix(')'))
                .and_then(|value| value.parse::<i32>().ok())
                == info.char_max_len
        }
        (expected, actual)
            if expected.starts_with("char") && matches!(actual, "character" | "char") =>
        {
            expected
                .trim_start_matches("char")
                .trim()
                .strip_prefix('(')
                .and_then(|value| value.strip_suffix(')'))
                .and_then(|value| value.parse::<i32>().ok())
                == info.char_max_len
        }
        ("text", "text" | "character varying") => true,
        ("integer", "integer" | "int4") => true,
        ("smallint", "smallint" | "int2") => true,
        ("bigint", "bigint" | "int8") => true,
        ("real", "real" | "float4") => true,
        ("double precision", "double precision" | "float8") => true,
        ("numeric", "numeric" | "decimal") => true,
        ("boolean", "boolean" | "bool") => true,
        ("money", "money") => true,
        ("interval", "interval") => true,
        ("bit", "bit") => true,
        ("bit varying", "bit varying" | "varbit") => true,
        ("cidr", "cidr") => true,
        ("inet", "inet") => true,
        ("macaddr", "macaddr") => true,
        ("uuid", "uuid") => true,
        ("bytea", "bytea") => true,
        ("json", "json") => true,
        ("jsonb", "jsonb") => true,
        ("date", "date") => true,
        ("time without time zone", "time without time zone" | "time") => true,
        ("timestamp without time zone", "timestamp without time zone" | "timestamp") => true,
        ("timestamp with time zone", "timestamp with time zone" | "timestamptz") => true,
        ("ltree", "ltree") => true,
        _ => false,
    }
}

pub(crate) fn build_entity_column_def<E>(
    column: E::Column,
    include_auto_increment: bool,
) -> Result<ColumnDef>
where
    E: EntityTrait,
    E::Model: TableMeta,
{
    let name = column.to_string();
    let definition = column.def();
    let db_type = resolve_column_db_type::<E::Model>(&name, definition.get_column_type())?;
    let is_auto_increment = include_auto_increment
        && E::PrimaryKey::auto_increment()
        && E::PrimaryKey::iter().any(|key| key.into_column().to_string() == name);
    let mut column_def = if is_auto_increment {
        if let Some(explicit) = explicit_column_db_type::<E::Model>(&name) {
            let mapped_type = col_type_to_sql(definition.get_column_type())?;
            ensure!(
                normalize_db_type(explicit)? == mapped_type,
                "{name}: 自增列 db_type 必须与集中映射结果 {mapped_type} 一致"
            );
        }
        // SeaORM 的 PostgreSQL builder 仅支持原生整数类型生成 IDENTITY。
        ColumnDef::new_with_type(
            Alias::new(&name),
            auto_increment_column_type(definition.get_column_type())?,
        )
    } else {
        let mut definition = ColumnDef::new(Alias::new(&name));
        definition.custom(db_type);
        definition
    };
    if !definition.is_null() {
        column_def.not_null();
    }
    if let Some(default) = definition.get_column_default() {
        column_def.default(default.clone());
    }
    if definition.is_unique() {
        column_def.unique_key();
    }
    if is_auto_increment {
        column_def.auto_increment();
    }
    Ok(column_def.take())
}

fn build_table_create<E>(schema: &str, table: &str) -> Result<String>
where
    E: EntityTrait,
    E::Model: TableMeta,
{
    let mut statement = Table::create()
        .table((Alias::new(schema), Alias::new(table)))
        .if_not_exists()
        .to_owned();
    let mut primary_columns = Vec::new();
    for column in E::Column::iter() {
        statement.col(build_entity_column_def::<E>(column, true)?);
    }
    for key in E::PrimaryKey::iter() {
        primary_columns.push(key.into_column().to_string());
    }
    if !primary_columns.is_empty() {
        let mut primary = Index::create();
        for column in &primary_columns {
            primary.col(Alias::new(column));
        }
        statement.primary_key(&mut primary);
    }
    Ok(statement.to_string(PostgresQueryBuilder))
}

fn explicit_column_db_type<M: TableMeta>(column: &str) -> Option<&'static str> {
    M::COLUMN_META
        .iter()
        .find(|meta| meta.name == column)
        .and_then(|meta| meta.db_type)
}

/// 字段类型只在这里解析：显式 `column_meta(db_type = "...")` 优先，否则查集中映射表。
pub(crate) fn resolve_column_db_type<M: TableMeta>(
    column: &str,
    column_type: &ColumnType,
) -> Result<String> {
    if let Some(db_type) = explicit_column_db_type::<M>(column) {
        return normalize_db_type(db_type);
    }
    col_type_to_sql(column_type)
}

fn auto_increment_column_type(column_type: &ColumnType) -> Result<ColumnType> {
    Ok(match column_type {
        ColumnType::TinyInteger | ColumnType::TinyUnsigned | ColumnType::SmallInteger => {
            ColumnType::SmallInteger
        }
        ColumnType::SmallUnsigned | ColumnType::Integer => ColumnType::Integer,
        ColumnType::Unsigned | ColumnType::BigInteger | ColumnType::BigUnsigned => {
            ColumnType::BigInteger
        }
        ColumnType::Year => ColumnType::SmallInteger,
        _ => bail!("PostgreSQL 自增列不支持类型: {column_type:?}"),
    })
}

fn normalize_db_type(db_type: &str) -> Result<String> {
    let value = db_type.trim();
    ensure!(!value.is_empty(), "column_meta db_type 不能为空");
    ensure!(value.len() <= 128, "column_meta db_type 过长: {db_type}");
    ensure!(
        value.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '_' | ' ' | '(' | ')' | ',' | '[' | ']' | '.')
        }),
        "column_meta db_type 包含非法字符: {db_type}"
    );

    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    for ch in value.chars() {
        match ch {
            '(' => parentheses += 1,
            ')' => {
                ensure!(parentheses > 0, "column_meta db_type 括号不匹配: {db_type}");
                parentheses -= 1;
            }
            '[' => brackets += 1,
            ']' => {
                ensure!(
                    brackets > 0,
                    "column_meta db_type 数组括号不匹配: {db_type}"
                );
                brackets -= 1;
            }
            _ => {}
        }
    }
    ensure!(
        parentheses == 0,
        "column_meta db_type 括号不匹配: {db_type}"
    );
    ensure!(
        brackets == 0,
        "column_meta db_type 数组括号不匹配: {db_type}"
    );

    let normalized = value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let base = normalized
        .split(['(', '['])
        .next()
        .unwrap_or_default()
        .trim();
    ensure!(
        !base.is_empty()
            && base
                .split('.')
                .all(|part| { part.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_') }),
        "column_meta db_type 不是合法类型名: {db_type}"
    );
    Ok(normalized)
}

/// PostgreSQL 集中类型映射表；未覆盖的类型直接报错，不再静默降级为 TEXT。
fn col_type_to_sql(column_type: &ColumnType) -> Result<String> {
    Ok(match column_type {
        ColumnType::Char(Some(length)) => format!("char({length})"),
        ColumnType::Char(None) => "char".into(),
        ColumnType::String(length) => match length {
            sea_orm::sea_query::StringLen::N(length) => format!("varchar({length})"),
            sea_orm::sea_query::StringLen::None | sea_orm::sea_query::StringLen::Max => {
                "text".into()
            }
        },
        ColumnType::Text => "text".into(),
        ColumnType::Blob | ColumnType::Binary(_) | ColumnType::VarBinary(_) => "bytea".into(),
        ColumnType::TinyInteger | ColumnType::TinyUnsigned | ColumnType::SmallInteger => {
            "smallint".into()
        }
        ColumnType::SmallUnsigned | ColumnType::Integer => "integer".into(),
        ColumnType::Unsigned | ColumnType::BigInteger | ColumnType::BigUnsigned => "bigint".into(),
        ColumnType::Float => "real".into(),
        ColumnType::Double => "double precision".into(),
        ColumnType::Decimal(Some((precision, scale))) => {
            format!("numeric({precision},{scale})")
        }
        ColumnType::Decimal(None) => "numeric".into(),
        ColumnType::DateTime | ColumnType::Timestamp => "timestamp without time zone".into(),
        ColumnType::TimestampWithTimeZone => "timestamp with time zone".into(),
        ColumnType::Time => "time without time zone".into(),
        ColumnType::Date => "date".into(),
        ColumnType::Year => "smallint".into(),
        ColumnType::Interval(..) => "interval".into(),
        ColumnType::Bit(Some(length)) => format!("bit({length})"),
        ColumnType::Bit(None) => "bit".into(),
        ColumnType::VarBit(length) => format!("bit varying({length})"),
        ColumnType::Boolean => "boolean".into(),
        ColumnType::Money(_) => "money".into(),
        ColumnType::Json => "json".into(),
        ColumnType::JsonBinary => "jsonb".into(),
        ColumnType::Uuid => "uuid".into(),
        ColumnType::Custom(iden) => normalize_db_type(&iden.to_string())?,
        ColumnType::Enum { name, .. } => normalize_db_type(&name.to_string())?,
        ColumnType::Array(inner) => format!("{}[]", col_type_to_sql(inner)?),
        ColumnType::Vector(Some(length)) => format!("vector({length})"),
        ColumnType::Vector(None) => "vector".into(),
        ColumnType::Cidr => "cidr".into(),
        ColumnType::Inet => "inet".into(),
        ColumnType::MacAddr => "macaddr".into(),
        ColumnType::LTree => "ltree".into(),
        _ => bail!("未配置 PostgreSQL 类型映射: {column_type:?}"),
    })
}

async fn apply_comments(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    table_comment: &str,
    column_comments: &[(&str, &str)],
) -> Result<()> {
    let mut sql = String::from("DO $$ BEGIN ");
    let table_sql = format!(
        "COMMENT ON TABLE {} IS '{}';",
        qualified(schema, table),
        quote_text(table_comment)
    );
    sql.push_str(&format!("EXECUTE '{}';", quote_text(&table_sql)));
    for (column, comment) in column_comments {
        let column_sql = format!(
            "COMMENT ON COLUMN {}.{} IS '{}';",
            qualified(schema, table),
            quote_ident(column),
            quote_text(comment)
        );
        sql.push_str(&format!(" EXECUTE '{}';", quote_text(&column_sql)));
    }
    sql.push_str(" END $$;");
    exec(conn, &sql).await
}

async fn table_exists(conn: &impl ConnectionTrait, schema: &str, table: &str) -> Result<bool> {
    Ok(conn
        .query_one_raw(Statement::from_sql_and_values(
            conn.get_database_backend(),
            "SELECT 1 FROM information_schema.tables WHERE table_schema = $1 AND table_name = $2",
            vec![schema.to_owned().into(), table.to_owned().into()],
        ))
        .await?
        .is_some())
}

async fn exec(conn: &impl ConnectionTrait, sql: &str) -> Result<()> {
    conn.execute_raw(Statement::from_string(conn.get_database_backend(), sql))
        .await?;
    Ok(())
}

fn ensure_postgres(conn: &DatabaseConnection) -> Result<()> {
    ensure!(
        conn.get_database_backend() == DatabaseBackend::Postgres,
        "实体自动建表仅支持 PostgreSQL"
    );
    Ok(())
}

fn quote_ident(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn quote_text(value: &str) -> String {
    value.replace('\'', "''")
}

fn qualified(schema: &str, table: &str) -> String {
    format!("{}.{}", quote_ident(schema), quote_ident(table))
}

/// 任务日志父表名。
pub const TASK_LOG_TABLE: &str = "scheduled_task_logs";

/// 按表名查已注册的分区元数据；未声明 `partition_by` 的表返回 None。
fn registered_partition_meta(table: &str) -> Option<crate::shared::table_meta::PartitionMeta> {
    inventory::iter::<crate::shared::entity_metadata::PartitionRegistration>()
        .find(|registration| registration.table == table)
        .map(|registration| registration.metadata)
}

/// 写入前确保指定分区表在当前日期所属周期内存在分区。
///
/// 分区策略、保留期全部来自 `#[table_meta]` 注册的元数据，新增分区表无需改这里。
pub async fn ensure_partition_for_table(
    conn: &impl ConnectionTrait,
    schema: &str,
    table: &str,
    date: chrono::NaiveDate,
) -> Result<()> {
    let metadata = registered_partition_meta(table)
        .ok_or_else(|| anyhow::anyhow!("{schema}.{table}: 未注册分区元数据"))?;
    let now = date.and_hms_opt(0, 0, 0).expect("零点合法");
    table_schema::ensure_current_partition(conn, schema, table, metadata, now).await
}

/// 已确认存在的任务日志分区日期；当天只需检查一次，跨天自动重新检查。
static TASK_LOG_PARTITION_DAY: OnceLock<tokio::sync::Mutex<Option<chrono::NaiveDate>>> =
    OnceLock::new();

/// 写入任务日志前确保当天分区。
/// 同一天首次写入才查元数据，避免每 10 秒重复查询；跨天后自动重新检查。
pub async fn ensure_task_log_partition(
    conn: &impl ConnectionTrait,
    date: &chrono::NaiveDate,
) -> Result<()> {
    let cache = TASK_LOG_PARTITION_DAY.get_or_init(|| tokio::sync::Mutex::new(None));
    let mut checked_date = cache.lock().await;
    if checked_date.as_ref().is_some_and(|checked| checked == date) {
        return Ok(());
    }
    ensure_partition_for_table(conn, "public", TASK_LOG_TABLE, *date).await?;
    *checked_date = Some(*date);
    Ok(())
}

/// 任务日志写入失败时清除缓存，让下一轮重新检查分区，避免分区被外部删除后持续写失败。
pub async fn invalidate_task_log_partition_cache() {
    if let Some(cache) = TASK_LOG_PARTITION_DAY.get() {
        *cache.lock().await = None;
    }
}

/// 遍历已注册分区表，维护 public Schema 的分区。
pub async fn maintain_all_table_partitions(conn: &impl ConnectionTrait) -> Result<String> {
    use crate::shared::entity_metadata::PartitionRegistration;

    let mut ensured = 0usize;
    let mut dropped = 0usize;
    let mut tables = 0usize;
    let mut details = Vec::new();
    for registration in inventory::iter::<PartitionRegistration>() {
        let result = table_schema::maintain_table_partition(
            conn,
            "public",
            registration.table,
            registration.metadata,
            true,
        )
        .await?;
        ensured += result.ensured;
        dropped += result.dropped;
        tables += 1;
        details.push(format!(
            "{}.{}: ensured {}, dropped {}",
            "public", registration.table, result.ensured, result.dropped
        ));
    }
    Ok(format!(
        "checked {tables} partitioned table(s); ensured {ensured} partition(s); dropped {dropped} expired partition(s); {};",
        details.join("; ")
    ))
}

#[cfg(test)]
#[allow(dead_code)]
mod fixtures {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    #[table_meta(
        table_comment = "自动建表测试表",
        label = "自动建表测试",
        scope = "platform",
        resource = "auto-schema-fixture",
        indexes = [
            index(name = "idx_auto_schema_fixture_name", columns = [("name", "asc")])
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "auto_schema_fixture")]
    pub struct Model {
        #[column_meta(comment = "主键", primary_key)]
        pub id: i64,
        #[column_meta(comment = "名称", max_length = 100)]
        pub name: String,
        #[column_meta(comment = "显式整数", db_type = "INTEGER")]
        #[sea_orm(column_name = "explicit_count")]
        pub explicit_total: u32,
        pub mapped_count: u32,
        #[column_meta(comment = "创建时间", default_value = "now()")]
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}

    pub mod both {
        use super::*;

        #[table_meta(table_comment = "双 Schema 自动建表测试表")]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "auto_schema_both_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }

    pub mod partitioned {
        use super::*;

        #[table_meta(
            table_comment = "自动分区建表测试表",
            label = "自动分区建表测试",
            scope = "platform",
            resource = "auto-schema-partition-fixture",
            partition_by = "created_at",
            partition_strategy = "range_month",
            indexes = [
                index(name = "idx_zz_auto_schema_fixture_name", columns = [("name", "asc")])
            ]
        )]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "zz_auto_schema_partition_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
            #[column_meta(comment = "名称", max_length = 100)]
            pub name: String,
            #[column_meta(comment = "显式整数", db_type = "INTEGER")]
            pub explicit_count: u32,
            #[column_meta(comment = "创建时间")]
            pub created_at: DateTime,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::auto_schema::fixtures::{partitioned, Model};
    use crate::shared::table_meta::{PartitionStrategy, TableMeta};
    use std::collections::BTreeSet;

    fn registration(table: &str) -> TableRegistration {
        inventory::iter::<TableRegistration>()
            .find(|registration| registration.table == table)
            .copied()
            .unwrap_or_else(|| panic!("{table} 未自动注册"))
    }

    #[test]
    fn table_meta_registers_new_entity_without_central_list() {
        let registration = registration("auto_schema_fixture");
        assert_eq!(registration.scope, TableSchemaScope::Public);
        assert_eq!(registration.schema, None);
        assert_eq!(<Model as TableMeta>::TABLE_COMMENT, "自动建表测试表");
    }

    #[test]
    fn scope_filters_platform_and_both() {
        assert!(registration("platform_users")
            .scope
            .applies_to(SchemaTarget::Public));
        assert!(registration("auto_schema_both_fixture")
            .scope
            .applies_to(SchemaTarget::Public));
    }

    #[test]
    fn support_tables_and_constraints_are_entity_driven() {
        for table in [
            "system_settings",
            "dictionary_types",
            "dictionary_items",
            "i18n_translations",
        ] {
            let registration = registration(table);
            assert_eq!(registration.scope, TableSchemaScope::Public, "{table}");
            assert!(
                registration.scope.applies_to(SchemaTarget::Public),
                "{table}"
            );
        }

        let settings = <crate::shared::settings::system_setting::Model as TableMeta>::INDEXES[0];
        assert!(settings.unique);
        assert_eq!(
            settings.columns[1].expression,
            Some("COALESCE(owner_id, 0::bigint)")
        );
        assert_eq!(
            <crate::shared::settings::system_setting::Model as TableMeta>::CHECKS[0].name,
            "system_settings_scope_check"
        );
        assert_eq!(
            <crate::shared::dictionary::dictionary_item::Model as TableMeta>::FOREIGN_KEYS[0]
                .referenced_table,
            "dictionary_types"
        );
        assert_eq!(
            <crate::shared::translation::i18n_translation::Model as TableMeta>::CHECKS[0].name,
            "i18n_translations_status_check"
        );
    }

    #[test]
    fn registrations_are_unique_per_target_schema() {
        let mut seen = BTreeSet::new();
        for registration in inventory::iter::<TableRegistration>() {
            if !registration.scope.applies_to(SchemaTarget::Public) {
                continue;
            }
            let schema = registration.schema.unwrap_or("public");
            assert!(
                seen.insert((schema, registration.table)),
                "重复实体注册: {schema}.{}",
                registration.table
            );
        }
    }

    #[test]
    fn partition_metadata_is_registered_for_generic_maintenance() {
        let metadata = <partitioned::Model as TableMeta>::PARTITION.unwrap();
        assert_eq!(metadata.column, "created_at");
        assert_eq!(metadata.strategy, PartitionStrategy::RangeMonth);
        assert_eq!(
            registration("zz_auto_schema_partition_fixture").scope,
            TableSchemaScope::Public
        );
    }

    #[test]
    fn write_time_partition_lookup_reads_registered_metadata() {
        let metadata = registered_partition_meta(TASK_LOG_TABLE).expect("任务日志已注册分区元数据");
        assert_eq!(metadata.column, "started_at");
        assert_eq!(metadata.strategy, PartitionStrategy::RangeDay);
        assert!(
            registered_partition_meta("users").is_none(),
            "非分区表不应命中"
        );
    }

    #[test]
    fn timestamp_type_changes_use_explicit_utc_conversion() {
        assert_eq!(
            column_type_change_sql(
                "public",
                "messages",
                "published_at",
                "timestamp with time zone",
                "timestamp without time zone",
            ),
            "ALTER TABLE \"public\".\"messages\" ALTER COLUMN \"published_at\" \
             TYPE timestamp with time zone USING \"published_at\" AT TIME ZONE 'UTC';"
        );
        assert_eq!(
            column_type_change_sql(
                "public",
                "messages",
                "published_at",
                "timestamp without time zone",
                "timestamp with time zone",
            ),
            "ALTER TABLE \"public\".\"messages\" ALTER COLUMN \"published_at\" \
             TYPE timestamp without time zone USING \"published_at\" AT TIME ZONE 'UTC';"
        );
        assert_eq!(
            column_type_change_sql("public", "files", "size", "bigint", "text"),
            "ALTER TABLE \"public\".\"files\" ALTER COLUMN \"size\" TYPE bigint \
             USING NULLIF(TRIM(\"size\"), '')::bigint;"
        );
        assert!(
            !column_type_change_sql("public", "menus", "name", "varchar(200)", "text")
                .contains("USING")
        );
        assert_eq!(
            column_type_change_sql(
                "public",
                "messages",
                "published_at",
                "timestamp with time zone",
                "text",
            ),
            "ALTER TABLE \"public\".\"messages\" ALTER COLUMN \"published_at\" \
             TYPE timestamp with time zone USING NULLIF(TRIM(\"published_at\"), '')::timestamp with time zone;"
        );
    }

    #[test]
    fn column_length_comparison_uses_information_schema_int4_values() {
        let varchar = ColInfo {
            data_type: "character varying".into(),
            char_max_len: Some(100),
            is_nullable: "NO".into(),
            column_default: None,
        };
        assert!(col_type_equal("varchar(100)", &varchar));
        assert!(!col_type_equal("varchar(50)", &varchar));

        let fixed_char = ColInfo {
            data_type: "character".into(),
            char_max_len: Some(64),
            ..varchar
        };
        assert!(col_type_equal("char(64)", &fixed_char));
        assert!(!col_type_equal("char(32)", &fixed_char));
        assert_eq!(
            col_type_to_sql(&ColumnType::Char(Some(64))).unwrap(),
            "char(64)"
        );
        assert_eq!(col_type_to_sql(&ColumnType::Char(None)).unwrap(), "char");
    }

    #[test]
    fn explicit_db_type_overrides_fallback_for_normal_and_partitioned_tables() {
        assert_eq!(
            resolve_column_db_type::<Model>("explicit_count", &ColumnType::Unsigned).unwrap(),
            "integer"
        );
        assert_eq!(
            resolve_column_db_type::<Model>("mapped_count", &ColumnType::Unsigned).unwrap(),
            "bigint"
        );
        assert_eq!(
            <Model as TableMeta>::COLUMN_META
                .iter()
                .find(|meta| meta.name == "explicit_count")
                .and_then(|meta| meta.db_type),
            Some("INTEGER")
        );

        let normal = build_table_create::<fixtures::Entity>("public", "type_fixture").unwrap();
        assert!(normal.contains("\"explicit_count\" integer"), "{normal}");
        assert!(normal.contains("\"mapped_count\" bigint"), "{normal}");
        assert!(normal.contains("PRIMARY KEY (\"id\")"), "{normal}");

        let metadata = <partitioned::Model as TableMeta>::PARTITION.unwrap();
        let partitioned = table_schema::build_partitioned_create::<partitioned::Entity>(
            "public",
            "type_partition_fixture",
            metadata,
        )
        .unwrap();
        assert!(
            partitioned.contains("\"explicit_count\" integer"),
            "{partitioned}"
        );
    }

    #[test]
    fn auto_increment_columns_keep_native_postgres_identity_support() {
        let sql =
            build_table_create::<crate::shared::storage::models::file::Entity>("public", "files")
                .unwrap();
        assert!(
            sql.contains("\"id\" bigint GENERATED BY DEFAULT AS IDENTITY"),
            "{sql}"
        );
        assert!(sql.contains("\"size\" bigint"), "{sql}");
        assert_eq!(
            auto_increment_column_type(&ColumnType::Unsigned).unwrap(),
            ColumnType::BigInteger
        );
        assert!(auto_increment_column_type(&ColumnType::Text).is_err());
    }

    #[test]
    fn centralized_postgres_mapping_covers_unsigned_and_common_types() {
        for (column_type, expected) in [
            (ColumnType::TinyUnsigned, "smallint"),
            (ColumnType::SmallUnsigned, "integer"),
            (ColumnType::Unsigned, "bigint"),
            (ColumnType::BigUnsigned, "bigint"),
            (ColumnType::Decimal(Some((12, 2))), "numeric(12,2)"),
            (
                ColumnType::TimestampWithTimeZone,
                "timestamp with time zone",
            ),
            (ColumnType::JsonBinary, "jsonb"),
            (
                ColumnType::VarBinary(sea_orm::sea_query::StringLen::N(32)),
                "bytea",
            ),
        ] {
            assert_eq!(col_type_to_sql(&column_type).unwrap(), expected);
        }
        assert_eq!(
            col_type_to_sql(&ColumnType::Array(sea_orm::sea_query::RcOrArc::new(
                ColumnType::Unsigned,
            )))
            .unwrap(),
            "bigint[]"
        );
    }

    #[test]
    fn explicit_db_type_is_normalized_and_rejects_unsafe_sql() {
        assert_eq!(
            normalize_db_type("  NUMERIC(12, 2)[]  ").unwrap(),
            "numeric(12, 2)[]"
        );
        for invalid in [
            "",
            "bigint; DROP TABLE users",
            "varchar(-1)",
            "bigint --",
            "varchar(255",
            "(bigint)",
        ] {
            assert!(normalize_db_type(invalid).is_err(), "{invalid}");
        }
    }
}
