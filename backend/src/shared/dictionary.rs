//! 平台维护的全局数据字典，供平台端统一使用。

use crate::shared::cache::CacheService;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::idgen;
use crate::shared::response::ValidateRequest;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use utoipa::ToSchema;

pub mod dictionary_type {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    #[table_meta(
        table_comment = "平台维护的全局数据字典类型",
        label = "字典类型",
        scope = "platform",
        resource = "dictionary-types",
        indexes = [
            index(name = "dictionary_types_code_key", columns = [("code", "asc")], unique)
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "dictionary_types", schema_name = "public")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        #[column_meta(max_length = 64)]
        pub code: String,
        #[column_meta(max_length = 100)]
        pub name: String,
        #[column_meta(default_value = "")]
        pub description: String,
        #[column_meta(default_value = "true")]
        pub enabled: bool,
        #[column_meta(default_value = "0")]
        pub sort: i32,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod dictionary_item {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    #[table_meta(
        table_comment = "平台维护的全局字典项",
        label = "字典项",
        scope = "platform",
        resource = "dictionary-items",
        indexes = [
            index(
                name = "dictionary_items_type_value_unique",
                columns = [("type_id", "asc"), ("value", "asc")],
                unique
            )
        ],
        foreign_keys = [
            foreign_key(
                name = "dictionary_items_type_id_fkey",
                columns = ["type_id"],
                referenced_table = "dictionary_types",
                referenced_columns = ["id"],
                on_delete = "cascade"
            )
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "dictionary_items", schema_name = "public")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        pub type_id: i64,
        #[column_meta(max_length = 100)]
        pub value: String,
        #[column_meta(max_length = 100)]
        pub label: String,
        #[column_meta(max_length = 30, default_value = "info")]
        pub tag_type: String,
        #[column_meta(default_value = "{}")]
        pub extra: Json,
        #[column_meta(default_value = "true")]
        pub enabled: bool,
        #[column_meta(default_value = "0")]
        pub sort: i32,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct DictionaryTypeView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    /// 字典类型编码，业务代码通过它读取字典，例如 order_status。
    pub code: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub sort: i32,
    pub item_count: i64,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct DictionaryItemView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub type_id: i64,
    pub type_code: String,
    /// 字典项业务值，例如 paid。
    pub value: String,
    /// 字典项显示名称，例如 已支付。
    pub label: String,
    pub tag_type: String,
    pub extra: Value,
    pub enabled: bool,
    pub sort: i32,
}

#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct DictionaryTypeRequest {
    /// 字典类型编码
    #[schema(required = true, min_length = 1, max_length = 64)]
    pub code: String,
    /// 字典名称
    #[schema(required = true, min_length = 1, max_length = 100)]
    pub name: String,
    /// 字典描述
    #[serde(default)]
    #[schema(max_length = 1000)]
    pub description: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub sort: i32,
}

impl ValidateRequest for DictionaryTypeRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        validate_code(&self.code, "字典类型编码")?;
        non_empty(&self.name, "字典名称")?;
        Ok(())
    }
}

#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct DictionaryItemRequest {
    #[serde(default, with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub type_id: i64,
    /// 字典值
    #[schema(required = true, min_length = 1, max_length = 100)]
    pub value: String,
    /// 字典标签
    #[schema(required = true, min_length = 1, max_length = 100)]
    pub label: String,
    /// 标签样式
    #[serde(default)]
    #[schema(max_length = 30)]
    pub tag_type: Option<String>,
    #[serde(default)]
    pub extra: Option<Value>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub sort: i32,
}

impl ValidateRequest for DictionaryItemRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        if self.type_id <= 0 {
            return Err(AppError::Validation("字典类型不能为空".into()));
        }
        validate_item(self)
    }
}

fn default_enabled() -> bool {
    true
}

#[derive(
    Debug, Deserialize, utoipa::IntoParams, utoipa::ToSchema, axboot_api_macro::ValidateRequest,
)]
#[into_params(parameter_in = Query)]
pub struct DictionaryQuery {
    /// 关键字
    #[param(max_length = 200)]
    pub keyword: Option<String>,
    /// 字典类型编码
    #[param(max_length = 64)]
    pub type_code: Option<String>,
    pub enabled: Option<bool>,
}

const DICTIONARY_TYPES_CACHE_PREFIX: &str = "dictionary:types:";
const DICTIONARY_ITEMS_CACHE_PREFIX: &str = "dictionary:items:";

fn query_hash(value: Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string().as_bytes()))
}

fn dictionary_types_cache_key(query: &DictionaryQuery) -> String {
    let keyword = query.keyword.as_deref().unwrap_or("").trim();
    format!(
        "{DICTIONARY_TYPES_CACHE_PREFIX}{}",
        query_hash(json!({"keyword": keyword, "enabled": query.enabled}))
    )
}

fn dictionary_items_cache_key(query: &DictionaryQuery, enabled_only: bool) -> String {
    let keyword = query.keyword.as_deref().unwrap_or("").trim();
    let type_code = query.type_code.as_deref().unwrap_or("").trim();
    format!(
        "{DICTIONARY_ITEMS_CACHE_PREFIX}{}",
        query_hash(json!({
            "keyword": keyword,
            "type_code": type_code,
            "enabled": query.enabled,
            "enabled_only": enabled_only
        }))
    )
}

async fn invalidate_types_cache(cache: &CacheService) {
    cache.delete_prefix(DICTIONARY_TYPES_CACHE_PREFIX).await;
}

async fn invalidate_items_cache(cache: &CacheService) {
    invalidate_types_cache(cache).await;
    cache.delete_prefix(DICTIONARY_ITEMS_CACHE_PREFIX).await;
}

fn validate_code(code: &str, field: &str) -> AppResult<String> {
    let code = code.trim().to_string();
    if code.is_empty()
        || code.len() > 64
        || !code.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' || c == '.'
        })
    {
        return Err(AppError::Validation(format!(
            "{field}只能包含小写字母、数字、下划线、连字符和小数点"
        )));
    }
    Ok(code)
}

fn non_empty(value: &str, field: &str) -> AppResult<String> {
    let value = value.trim().to_string();
    if value.is_empty() || value.len() > 100 {
        return Err(AppError::Validation(format!(
            "{field}不能为空且不能超过 100 字"
        )));
    }
    Ok(value)
}

pub async fn list_types(
    pool: &PgPool,
    cache: &CacheService,
    query: &DictionaryQuery,
) -> AppResult<Vec<DictionaryTypeView>> {
    let cache_key = dictionary_types_cache_key(query);
    if let Some(cached) = cache.get_json::<Vec<DictionaryTypeView>>(&cache_key).await {
        return Ok(cached);
    }

    let keyword = query.keyword.as_deref().unwrap_or("").trim();
    let rows = sqlx::query_as::<_, (i64, String, String, String, bool, i32, i64)>(
        "SELECT t.id, t.code, t.name, t.description, t.enabled, t.sort, COUNT(i.id) \
         FROM public.dictionary_types t LEFT JOIN public.dictionary_items i ON i.type_id = t.id \
         WHERE ($1 = '' OR t.code ILIKE '%' || $1 || '%' OR t.name ILIKE '%' || $1 || '%') \
           AND ($2::boolean IS NULL OR t.enabled = $2) \
         GROUP BY t.id ORDER BY t.sort, t.code",
    )
    .bind(keyword)
    .bind(query.enabled)
    .fetch_all(pool)
    .await?;
    let result: Vec<DictionaryTypeView> = rows
        .into_iter()
        .map(
            |(id, code, name, description, enabled, sort, item_count)| DictionaryTypeView {
                id,
                code,
                name,
                description,
                enabled,
                sort,
                item_count,
            },
        )
        .collect();
    cache.set_json(&cache_key, &result, None).await;
    Ok(result)
}

pub async fn list_items(
    pool: &PgPool,
    cache: &CacheService,
    query: &DictionaryQuery,
    enabled_only: bool,
) -> AppResult<Vec<DictionaryItemView>> {
    let cache_key = dictionary_items_cache_key(query, enabled_only);
    if let Some(cached) = cache.get_json::<Vec<DictionaryItemView>>(&cache_key).await {
        return Ok(cached);
    }

    let keyword = query.keyword.as_deref().unwrap_or("").trim();
    let type_code = query.type_code.as_deref().unwrap_or("").trim();
    let rows = sqlx::query_as::<_, (i64, i64, String, String, String, String, Value, bool, i32)>(
        "SELECT i.id, i.type_id, t.code, i.value, i.label, i.tag_type, i.extra, i.enabled, i.sort \
         FROM public.dictionary_items i JOIN public.dictionary_types t ON t.id = i.type_id \
         WHERE ($1 = '' OR i.value ILIKE '%' || $1 || '%' OR i.label ILIKE '%' || $1 || '%') \
           AND ($2::text IS NULL OR t.code = $2) \
           AND ($3::boolean IS NULL OR i.enabled = $3) \
           AND (NOT $4 OR (i.enabled AND t.enabled)) \
         ORDER BY i.sort, i.value",
    )
    .bind(keyword)
    .bind(type_code)
    .bind(query.enabled)
    .bind(enabled_only)
    .fetch_all(pool)
    .await?;
    let result: Vec<DictionaryItemView> = rows
        .into_iter()
        .map(
            |(id, type_id, type_code, value, label, tag_type, extra, enabled, sort)| {
                DictionaryItemView {
                    id,
                    type_id,
                    type_code,
                    value,
                    label,
                    tag_type,
                    extra,
                    enabled,
                    sort,
                }
            },
        )
        .collect();
    cache.set_json(&cache_key, &result, None).await;
    Ok(result)
}

pub async fn create_type(
    state: &AppState,
    req: DictionaryTypeRequest,
) -> AppResult<DictionaryTypeView> {
    let code = validate_code(&req.code, "字典类型编码")?;
    let name = non_empty(&req.name, "字典名称")?;
    let id = idgen::next_id();
    sqlx::query(
        "INSERT INTO public.dictionary_types (id, code, name, description, enabled, sort) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(&code)
    .bind(&name)
    .bind(req.description.unwrap_or_default())
    .bind(req.enabled)
    .bind(req.sort)
    .execute(&state.sqlx_pool)
    .await
    .map_err(|error| map_duplicate(error, "字典编码已存在"))?;
    invalidate_types_cache(&state.cache).await;
    get_type(&state.sqlx_pool, id).await
}

pub async fn update_type(
    state: &AppState,
    id: i64,
    req: DictionaryTypeRequest,
) -> AppResult<DictionaryTypeView> {
    let code = validate_code(&req.code, "字典类型编码")?;
    let name = non_empty(&req.name, "字典名称")?;
    let result = sqlx::query(
        "UPDATE public.dictionary_types SET code=$2, name=$3, description=$4, enabled=$5, sort=$6 \
         WHERE id=$1",
    )
    .bind(id)
    .bind(&code)
    .bind(&name)
    .bind(req.description.unwrap_or_default())
    .bind(req.enabled)
    .bind(req.sort)
    .execute(&state.sqlx_pool)
    .await
    .map_err(|error| map_duplicate(error, "字典编码已存在"))?;
    ensure_affected(result.rows_affected(), "字典类型不存在")?;
    // 类型编码和启用状态也参与字典项查询与启用过滤，必须同时失效两类缓存。
    invalidate_items_cache(&state.cache).await;
    get_type(&state.sqlx_pool, id).await
}

pub async fn delete_type(state: &AppState, id: i64) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM public.dictionary_types WHERE id=$1")
        .bind(id)
        .execute(&state.sqlx_pool)
        .await?;
    ensure_affected(result.rows_affected(), "字典类型不存在")?;
    invalidate_items_cache(&state.cache).await;
    Ok(())
}

pub async fn create_item(
    state: &AppState,
    req: DictionaryItemRequest,
) -> AppResult<DictionaryItemView> {
    validate_item(&req)?;
    ensure_type(&state.sqlx_pool, req.type_id).await?;
    let id = idgen::next_id();
    sqlx::query(
        "INSERT INTO public.dictionary_items \
         (id, type_id, value, label, tag_type, extra, enabled, sort) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(id)
    .bind(req.type_id)
    .bind(req.value.trim())
    .bind(req.label.trim())
    .bind(req.tag_type.unwrap_or_else(|| "info".to_string()))
    .bind(req.extra.unwrap_or_else(|| serde_json::json!({})))
    .bind(req.enabled)
    .bind(req.sort)
    .execute(&state.sqlx_pool)
    .await
    .map_err(|error| map_duplicate(error, "该字典类型下已存在相同值"))?;
    invalidate_items_cache(&state.cache).await;
    get_item(&state.sqlx_pool, id).await
}

pub async fn update_item(
    state: &AppState,
    id: i64,
    req: DictionaryItemRequest,
) -> AppResult<DictionaryItemView> {
    validate_item(&req)?;
    ensure_type(&state.sqlx_pool, req.type_id).await?;
    let result = sqlx::query(
        "UPDATE public.dictionary_items SET type_id=$2,value=$3,label=$4,tag_type=$5,extra=$6,enabled=$7,sort=$8 \
         WHERE id=$1",
    )
    .bind(id)
    .bind(req.type_id)
    .bind(req.value.trim())
    .bind(req.label.trim())
    .bind(req.tag_type.unwrap_or_else(|| "info".to_string()))
    .bind(req.extra.unwrap_or_else(|| serde_json::json!({})))
    .bind(req.enabled)
    .bind(req.sort)
    .execute(&state.sqlx_pool)
    .await
    .map_err(|error| map_duplicate(error, "该字典类型下已存在相同值"))?;
    ensure_affected(result.rows_affected(), "字典项不存在")?;
    invalidate_items_cache(&state.cache).await;
    get_item(&state.sqlx_pool, id).await
}

pub async fn delete_item(state: &AppState, id: i64) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM public.dictionary_items WHERE id=$1")
        .bind(id)
        .execute(&state.sqlx_pool)
        .await?;
    ensure_affected(result.rows_affected(), "字典项不存在")?;
    invalidate_items_cache(&state.cache).await;
    Ok(())
}

fn validate_item(req: &DictionaryItemRequest) -> AppResult<()> {
    non_empty(&req.value, "字典值")?;
    non_empty(&req.label, "字典标签")?;
    if req.extra.as_ref().is_some_and(|extra| !extra.is_object()) {
        return Err(AppError::Validation("扩展信息必须是 JSON 对象".to_string()));
    }
    Ok(())
}

async fn ensure_type(pool: &PgPool, id: i64) -> AppResult<()> {
    let exists = sqlx::query_scalar::<_, i64>("SELECT id FROM public.dictionary_types WHERE id=$1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .is_some();
    if exists {
        Ok(())
    } else {
        Err(AppError::NotFound("字典类型不存在".to_string()))
    }
}

async fn get_type(pool: &PgPool, id: i64) -> AppResult<DictionaryTypeView> {
    let row = sqlx::query_as::<_, (i64, String, String, String, bool, i32, i64)>(
        "SELECT t.id,t.code,t.name,t.description,t.enabled,t.sort,COUNT(i.id) \
         FROM public.dictionary_types t LEFT JOIN public.dictionary_items i ON i.type_id=t.id \
         WHERE t.id=$1 GROUP BY t.id",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("字典类型不存在".to_string()))?;
    let (id, code, name, description, enabled, sort, item_count) = row;
    Ok(DictionaryTypeView {
        id,
        code,
        name,
        description,
        enabled,
        sort,
        item_count,
    })
}

async fn get_item(pool: &PgPool, id: i64) -> AppResult<DictionaryItemView> {
    let row = sqlx::query_as::<_, (i64, i64, String, String, String, String, Value, bool, i32)>(
        "SELECT i.id,i.type_id,t.code,i.value,i.label,i.tag_type,i.extra,i.enabled,i.sort \
         FROM public.dictionary_items i JOIN public.dictionary_types t ON t.id=i.type_id WHERE i.id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("字典项不存在".to_string()))?;
    let (id, type_id, type_code, value, label, tag_type, extra, enabled, sort) = row;
    Ok(DictionaryItemView {
        id,
        type_id,
        type_code,
        value,
        label,
        tag_type,
        extra,
        enabled,
        sort,
    })
}

fn ensure_affected(rows: u64, message: &str) -> AppResult<()> {
    if rows == 0 {
        Err(AppError::NotFound(message.to_string()))
    } else {
        Ok(())
    }
}

fn map_duplicate(error: sqlx::Error, message: &str) -> AppError {
    match error {
        sqlx::Error::Database(ref db) if db.is_unique_violation() => {
            AppError::Validation(message.to_string())
        }
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(
        keyword: Option<&str>,
        type_code: Option<&str>,
        enabled: Option<bool>,
    ) -> DictionaryQuery {
        DictionaryQuery {
            keyword: keyword.map(str::to_string),
            type_code: type_code.map(str::to_string),
            enabled,
        }
    }

    #[test]
    fn dictionary_cache_keys_normalize_query_values() {
        assert_eq!(
            dictionary_types_cache_key(&query(None, None, None)),
            dictionary_types_cache_key(&query(Some("  "), None, None))
        );
        assert_eq!(
            dictionary_items_cache_key(&query(Some(" paid "), Some(" order "), None), false),
            dictionary_items_cache_key(&query(Some("paid"), Some("order"), None), false)
        );
        assert_ne!(
            dictionary_items_cache_key(&query(None, None, None), false),
            dictionary_items_cache_key(&query(None, None, None), true)
        );
    }
}
