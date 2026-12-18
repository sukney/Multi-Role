//! 外键解析：把关系表的 `code / name → id` 一次性预加载。
//!
//! 表名只来自 `FOREIGN_KEYS` 元数据（编译期常量），不拼接任何前端输入，
//! 因此不存在 SQL 注入面；归属值作为绑定参数传入。

use crate::shared::errors::{AppError, AppResult};
use crate::shared::grid::GridScope;
use sea_orm::{ConnectionTrait, DbBackend, FromQueryResult, Statement, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct RelationMap {
    /// 外键目标表名（排查与日志用）。
    #[allow(dead_code)]
    pub table: String,
    pub by_id: HashMap<i64, String>,
    pub by_code: HashMap<String, i64>,
    pub by_name: HashMap<String, Vec<i64>>,
    /// 模板下拉用：去重后的 (编码, 展示名)。
    pub entries: Vec<(String, String)>,
}

impl RelationMap {
    /// 展示名：优先名称，其次编码。
    pub fn display(&self, id: i64) -> Option<&str> {
        self.by_id.get(&id).map(String::as_str)
    }

    /// 导入解析：编码精确匹配优先，其次名称唯一匹配。
    pub fn resolve(&self, text: &str) -> Result<i64, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("不能为空".into());
        }
        if let Some(id) = self.by_code.get(text) {
            return Ok(*id);
        }
        // 允许模板里的「code ｜ 名称」写法
        if let Some((code, _)) = text.split_once('｜') {
            if let Some(id) = self.by_code.get(code.trim()) {
                return Ok(*id);
            }
            if let Some(id) = self.by_code.get(&code.trim().to_ascii_uppercase()) {
                return Ok(*id);
            }
        }
        match self.by_name.get(text) {
            Some(ids) if ids.len() == 1 => Ok(ids[0]),
            Some(ids) if ids.len() > 1 => {
                Err(format!("「{text}」匹配到 {} 条，请改填编码", ids.len()))
            }
            _ => Err(format!("「{text}」不存在")),
        }
    }
}

#[derive(Debug, FromQueryResult)]
struct RelationRow {
    id: i64,
    code: Option<String>,
    name: Option<String>,
}

/// 预加载一张关系表；给了归属作用域时按作用域列过滤（列名由实体声明）。
pub async fn load<C: ConnectionTrait>(
    db: &C,
    table: &str,
    scope: Option<GridScope>,
) -> AppResult<RelationMap> {
    // 表名只来自实体的外键元数据（编译期常量）。用全局表注册表校验，
    // 平台表（orgs / roles / menus）与业务表一视同仁。
    if !is_registered_table(table) {
        return Err(AppError::internal(format!("非法关系表名：{table}")));
    }

    let (sql, values) = match scope {
        Some(scope) => (
            format!(
                "SELECT id, code, name FROM {table} WHERE \"{}\" = $1",
                scope.column
            ),
            vec![Value::BigInt(Some(scope.value))],
        ),
        None => (format!("SELECT id, code, name FROM {table}"), Vec::new()),
    };

    let statement = Statement::from_sql_and_values(DbBackend::Postgres, sql, values);

    let rows = db.query_all_raw(statement).await?;
    let mut map = RelationMap {
        table: table.to_string(),
        ..Default::default()
    };
    for row in rows {
        let record = RelationRow::from_query_result(&row, "")?;
        let display = record
            .name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| record.code.clone())
            .unwrap_or_else(|| record.id.to_string());
        map.by_id.insert(record.id, display.clone());
        if let Some(code) = record.code {
            let trimmed = code.trim().to_string();
            if !trimmed.is_empty() {
                map.entries.push((trimmed.clone(), display.clone()));
                map.by_code.insert(trimmed.clone(), record.id);
                map.by_code
                    .entry(trimmed.to_ascii_uppercase())
                    .or_insert(record.id);
            }
        }
        if let Some(name) = record.name {
            let trimmed = name.trim().to_string();
            if !trimmed.is_empty() {
                map.by_name.entry(trimmed).or_default().push(record.id);
            }
        }
    }
    Ok(map)
}

/// 表名是否在 `#[table_meta]` 全局注册表里（编译期常量，非前端输入）。
fn is_registered_table(table: &str) -> bool {
    inventory::iter::<crate::shared::auto_schema::TableRegistration>()
        .any(|registration| registration.table == table)
}