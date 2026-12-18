//! 全局与部门级系统设置。所有配置存放在 public 表，按全局与部门层级组织。
//!
//! 配置按 JSON 块保存；读取时按“全局 → 部门”逐层覆盖，便于不同部门复用默认配置。
//! 后端不感知具体设置项，字段名符合 secret/password/token/webhook 等规则的凭据会自动加密和脱敏。

use crate::shared::crypto;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::response::ValidateRequest;
use sea_orm::{ConnectionTrait, DbBackend, FromQueryResult, Statement, TransactionTrait};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

pub mod system_setting {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    #[table_meta(
        table_comment = "全局及部门系统设置",
        label = "系统设置",
        scope = "platform",
        resource = "system-settings",
        indexes = [
            index(
                name = "system_settings_unique_owner",
                columns = [
                    ("scope", "asc"),
                    expr("COALESCE(owner_id, 0::bigint)"),
                    ("category", "asc")
                ],
                unique
            )
        ],
        checks = [
            check(
                name = "system_settings_scope_check",
                expression = "scope IN ('global','org')"
            )
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "system_settings", schema_name = "public")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        #[column_meta(max_length = 20)]
        pub scope: String,
        pub owner_id: Option<i64>,
        #[column_meta(max_length = 64)]
        pub category: String,
        #[column_meta(default_value = "{}")]
        pub config: Json,
        #[sea_orm(default_value = "now()")]
        pub created_at: DateTime,
        #[sea_orm(default_value = "now()")]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingScope {
    Global,
    Org,
}

impl SettingScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Org => "org",
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SettingView {
    /// 设置分类编码，例如 site、upload、payment。
    pub category: String,
    /// 当前层级的 JSON 配置块。
    pub config: Value,
    /// 合并全局与部门配置后的最终生效值。
    pub effective_config: Value,
    pub updated_at: chrono::NaiveDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SaveSettingRequest {
    /// 当前层级的完整 JSON 配置块，保存后整体替换该分类。
    pub config: Value,
}

impl ValidateRequest for SaveSettingRequest {
    fn validate_request(&self) -> AppResult<()> {
        if !self.config.is_object() {
            return Err(AppError::Validation("设置配置必须是 JSON 对象".to_string()));
        }
        Ok(())
    }
}

#[derive(FromQueryResult)]
struct SettingRow {
    category: String,
    scope: String,
    config: String,
    updated_at: chrono::NaiveDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingWriteResult {
    pub category: String,
    pub effective_config: Value,
    pub updated_at: chrono::NaiveDateTime,
}

pub fn validate_category(category: &str) -> AppResult<()> {
    if category.is_empty()
        || category.len() > 64
        || !category
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(AppError::Validation(
            "设置分类只能包含小写字母、数字、连字符和下划线".to_string(),
        ));
    }
    Ok(())
}

pub async fn list_effective<C: ConnectionTrait>(
    conn: &C,
    org_id: Option<i64>,
) -> AppResult<Vec<SettingView>> {
    list_effective_filtered(conn, org_id, None)
        .await
        .map(|views| views.into_iter().map(sanitize_setting_view).collect())
}

fn sanitize_setting_view(mut view: SettingView) -> SettingView {
    view.config = crypto::mask(&view.config);
    view.effective_config = crypto::mask(&view.effective_config);
    view
}

async fn list_effective_filtered<C: ConnectionTrait>(
    conn: &C,
    org_id: Option<i64>,
    category: Option<&str>,
) -> AppResult<Vec<SettingView>> {
    let current_scope = if org_id.is_some() { "org" } else { "global" };
    let result = conn
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT category, scope, config::text, updated_at FROM public.system_settings \
             WHERE ((scope = 'global' AND owner_id IS NULL) \
                OR (scope = 'org' AND owner_id = $1)) \
               AND ($2::text IS NULL OR category = $2) \
             ORDER BY category, CASE scope WHEN 'global' THEN 0 ELSE 1 END",
            vec![org_id.into(), category.map(str::to_string).into()],
        ))
        .await?;
    let rows = result
        .iter()
        .map(|row| SettingRow::from_query_result(row, ""))
        .collect::<Result<Vec<_>, _>>()?;

    let mut merged: std::collections::BTreeMap<String, (Value, Value, chrono::NaiveDateTime)> =
        std::collections::BTreeMap::new();
    for row in rows {
        let SettingRow {
            category,
            scope,
            config,
            updated_at,
        } = row;
        let config: Value = serde_json::from_str(&config)
            .map_err(|error| AppError::internal(format!("invalid stored settings: {error}")))?;
        let entry = merged.entry(category.clone()).or_insert_with(|| {
            (
                Value::Object(serde_json::Map::new()),
                Value::Object(serde_json::Map::new()),
                chrono::DateTime::<chrono::Utc>::UNIX_EPOCH.naive_utc(),
            )
        });
        if scope == current_scope {
            entry.0 = config.clone();
        }
        merge_objects(&mut entry.1, &config);
        entry.2 = updated_at;
    }

    Ok(merged
        .into_iter()
        .filter(|(category, _)| {
            !(org_id.is_some()
                && matches!(category.as_str(), crate::shared::storage::config::CATEGORY))
        })
        .map(
            |(category, (config, effective_config, updated_at))| SettingView {
                category,
                config,
                effective_config,
                updated_at,
            },
        )
        .collect())
}

pub async fn get_effective<C: ConnectionTrait>(
    conn: &C,
    category: &str,
    org_id: Option<i64>,
) -> AppResult<SettingView> {
    validate_category(category)?;
    if org_id.is_some() && category == crate::shared::storage::config::CATEGORY {
        return Err(AppError::Forbidden(
            "对象存储配置仅支持平台级设置".to_string(),
        ));
    }
    list_effective_filtered(conn, org_id, Some(category))
        .await?
        .into_iter()
        .find(|item| item.category == category)
        .map(sanitize_setting_view)
        .ok_or_else(|| AppError::NotFound("设置分类不存在".to_string()))
}

/// 内部读取出口（含密文）；调用方必须保证结果不会直接进入 HTTP 响应或日志。
pub async fn get_effective_raw<C: ConnectionTrait>(
    conn: &C,
    category: &str,
    org_id: Option<i64>,
) -> AppResult<SettingView> {
    validate_category(category)?;
    list_effective_filtered(conn, org_id, Some(category))
        .await?
        .into_iter()
        .find(|item| item.category == category)
        .ok_or_else(|| AppError::NotFound("设置分类不存在".to_string()))
}

pub async fn save(
    state: &AppState,
    category: &str,
    scope: SettingScope,
    owner_id: Option<i64>,
    request: SaveSettingRequest,
) -> AppResult<SettingWriteResult> {
    let txn = state.public_db.begin().await?;
    let result = save_scoped(
        &txn,
        category,
        scope,
        owner_id,
        request,
        &state.config.credential_encryption_key,
    )
    .await?;
    txn.commit().await?;
    Ok(result)
}

/// 在调用方事务内保存设置。
pub async fn save_scoped<C: ConnectionTrait>(
    conn: &C,
    category: &str,
    scope: SettingScope,
    owner_id: Option<i64>,
    request: SaveSettingRequest,
    credential_encryption_key: &str,
) -> AppResult<SettingWriteResult> {
    validate_category(category)?;
    if category == crate::shared::storage::config::CATEGORY && scope == SettingScope::Org {
        return Err(AppError::Forbidden(
            "对象存储配置仅支持平台级设置".to_string(),
        ));
    }
    if !request.config.is_object() {
        return Err(AppError::Validation("设置配置必须是 JSON 对象".to_string()));
    }
    if category == crate::shared::storage::config::CATEGORY {
        crate::shared::storage::config::validate_value(&request.config)?;
    }
    let expected_owner = match scope {
        SettingScope::Global => None,
        SettingScope::Org => {
            Some(owner_id.ok_or_else(|| AppError::Validation("部门设置必须指定归属".to_string()))?)
        }
    };
    if owner_id != expected_owner {
        return Err(AppError::Validation("设置归属与作用域不匹配".to_string()));
    }

    let stored_config = if crypto::has_secret_fields(&request.config) {
        let existing = load_current_config(conn, scope, owner_id, category).await?;
        crypto::prepare_for_storage(&request.config, &existing, credential_encryption_key)?
    } else {
        request.config
    };
    let updated_at = chrono::Utc::now().naive_utc();
    conn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO public.system_settings (scope, owner_id, category, config, updated_at) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (scope, COALESCE(owner_id, 0), category) \
         DO UPDATE SET config = EXCLUDED.config, updated_at = EXCLUDED.updated_at",
        vec![
            scope.as_str().into(),
            owner_id.into(),
            category.into(),
            stored_config.into(),
            updated_at.into(),
        ],
    ))
    .await?;

    let effective = get_effective_raw(conn, category, owner_id)
        .await?
        .effective_config;
    if category == crate::shared::storage::config::CATEGORY {
        let decrypted = crypto::decrypt_config(effective.clone(), credential_encryption_key)?;
        let parsed: crate::shared::storage::config::StorageConfig =
            serde_json::from_value(decrypted)
                .map_err(|error| AppError::Validation(format!("存储配置格式无效: {error}")))?;
        parsed.validate()?;
    }
    Ok(SettingWriteResult {
        category: category.to_string(),
        effective_config: crypto::mask(&effective),
        updated_at,
    })
}

async fn load_current_config<C: ConnectionTrait>(
    conn: &C,
    scope: SettingScope,
    owner_id: Option<i64>,
    category: &str,
) -> AppResult<Value> {
    let row = conn
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT config::text FROM public.system_settings \
             WHERE scope = $1 AND owner_id IS NOT DISTINCT FROM $2 AND category = $3",
            vec![scope.as_str().into(), owner_id.into(), category.into()],
        ))
        .await?;
    row.map(|row| row.try_get_by_index::<String>(0))
        .transpose()?
        .map(|value| {
            serde_json::from_str(&value)
                .map_err(|error| AppError::internal(format!("invalid stored settings: {error}")))
        })
        .transpose()
        .map(Option::unwrap_or_default)
}

/// 删除当前层级设置，使后续读取恢复平台默认。
#[allow(dead_code)] // 框架公共 API：业务侧按层级清空设置
pub async fn delete_scoped<C: ConnectionTrait>(
    conn: &C,
    category: &str,
    scope: SettingScope,
    owner_id: Option<i64>,
) -> AppResult<SettingWriteResult> {
    validate_category(category)?;
    if category == crate::shared::storage::config::CATEGORY && scope == SettingScope::Org {
        return Err(AppError::Forbidden(
            "对象存储配置仅支持平台级设置".to_string(),
        ));
    }
    let updated_at = chrono::Utc::now().naive_utc();
    conn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "DELETE FROM public.system_settings \
         WHERE scope = $1 AND owner_id IS NOT DISTINCT FROM $2 AND category = $3",
        vec![scope.as_str().into(), owner_id.into(), category.into()],
    ))
    .await?;
    let effective = get_effective_raw(conn, category, owner_id)
        .await
        .map(|view| view.effective_config)
        .unwrap_or_else(|_| serde_json::json!({}));
    Ok(SettingWriteResult {
        category: category.to_string(),
        effective_config: crypto::mask(&effective),
        updated_at,
    })
}

fn merge_objects(target: &mut Value, source: &Value) {
    if let (Some(target), Some(source)) = (target.as_object_mut(), source.as_object()) {
        for (key, value) in source {
            match (target.get_mut(key), value) {
                (Some(existing), Value::Object(_)) => merge_objects(existing, value),
                (_, _) => {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
    }
}
