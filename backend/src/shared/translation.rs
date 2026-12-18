//! 数据库驱动的响应消息翻译、进程内缓存与 AI 兼容接口自动翻译。

use crate::shared::config::I18nConfig;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::idgen;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::ValidateRequest;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::RwLock;
use utoipa::{IntoParams, ToSchema};

pub mod i18n_translation {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    #[table_meta(
        table_comment = "平台维护的响应消息翻译及自动翻译状态",
        label = "响应翻译",
        scope = "platform",
        resource = "i18n-translations",
        indexes = [
            index(
                name = "i18n_translations_unique_source",
                columns = [("source_hash", "asc"), ("source_language", "asc"), ("target_language", "asc")],
                unique
            )
        ],
        checks = [
            check(
                name = "i18n_translations_status_check",
                expression = "status IN ('pending','translated','failed')"
            )
        ]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "i18n_translations", schema_name = "public")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        #[sea_orm(column_type = "Char(Some(64))")]
        pub source_hash: String,
        pub source_text: String,
        #[column_meta(max_length = 16, default_value = "zh-CN")]
        pub source_language: String,
        #[column_meta(max_length = 16, default_value = "en")]
        pub target_language: String,
        pub translated_text: Option<String>,
        #[column_meta(max_length = 16, default_value = "pending")]
        pub status: String,
        #[column_meta(max_length = 32)]
        pub provider: Option<String>,
        #[column_meta(default_value = "")]
        pub last_error: String,
        #[column_meta(default_value = "true")]
        pub enabled: bool,
        #[sea_orm(default_value = "now()")]
        pub created_at: DateTime,
        #[sea_orm(default_value = "now()")]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

const SOURCE_LANGUAGE: &str = "zh-CN";
const TARGET_LANGUAGE: &str = "en";
const AI_PROVIDER: &str = "ai-compatible";
const MAX_SOURCE_LENGTH: usize = 4000;
const MAX_TRANSLATION_LENGTH: usize = 8000;
const BUILTIN_TRANSLATIONS: &[(&str, &str)] = &[
    ("ok", "OK"),
    ("接口不存在", "API endpoint not found"),
    (
        "未授权或登录已失效，请重新登录",
        "Unauthorized or session expired. Please sign in again.",
    ),
    ("账号或密码错误", "Invalid username or password"),
    (
        "服务器内部错误，请稍后重试",
        "Internal server error. Please try again later.",
    ),
    ("请求体格式错误", "Invalid request body"),
    ("查询参数格式错误", "Invalid query parameters"),
    ("设置分类不存在", "Setting category not found"),
    ("设置配置必须是 JSON 对象", "Settings must be a JSON object"),
    (
        "设置分类只能包含小写字母、数字、连字符和下划线",
        "Setting category may contain only lowercase letters, digits, hyphens and underscores",
    ),
    (
        "设置归属与作用域不匹配",
        "Setting owner does not match its scope",
    ),
    (
        "无权访问该部门",
        "You do not have access to this department",
    ),
    ("无权访问该用户", "You do not have access to this user"),
    ("字典类型不存在", "Dictionary type not found"),
    ("字典项不存在", "Dictionary item not found"),
    ("字典编码已存在", "Dictionary code already exists"),
    (
        "该字典类型下已存在相同值",
        "This dictionary type already contains the value",
    ),
    (
        "扩展信息必须是 JSON 对象",
        "Extra information must be a JSON object",
    ),
    ("用户名不能为空", "Username is required"),
    ("用户名已存在", "Username already exists"),
    ("邮箱已存在", "Email already exists"),
    ("手机号已存在", "Phone number already exists"),
    ("用户不存在", "User not found"),
    (
        "不能删除当前登录用户",
        "You cannot delete the signed-in user",
    ),
    ("角色编码不能为空", "Role code is required"),
    ("角色编码已存在", "Role code already exists"),
    ("角色不存在", "Role not found"),
    (
        "部门名称和编码不能为空",
        "Department name and code are required",
    ),
    ("部门编码已存在", "Department code already exists"),
    ("部门不存在", "Department not found"),
    ("请先删除子部门", "Delete child departments first"),
    (
        "部门下仍有用户，不能删除",
        "Department still contains users",
    ),
    (
        "不能把部门移动到自己的子部门下",
        "A department cannot be moved under its descendant",
    ),
    ("非法的 schema 名称", "Invalid schema name"),
    (
        "schema 名称不能超过 63 个字节",
        "Schema name cannot exceed 63 bytes",
    ),
    (
        "无权访问该资源",
        "You do not have permission to access this resource",
    ),
];
const BUILTIN_TEMPLATES: &[(&str, &str)] = &[
    (
        "账号已锁定，请 {} 分钟后重试",
        "Account locked. Try again in {} minute(s).",
    ),
    (
        "密码错误次数过多，账号已锁定 {} 分钟",
        "Too many failed password attempts. Account locked for {} minute(s).",
    ),
    ("请求体格式错误: {}", "Invalid request body: {}"),
    ("查询参数格式错误: {}", "Invalid query parameters: {}"),
];
#[derive(Debug, Clone)]
struct NormalizedMessage {
    source: String,
    arguments: Vec<String>,
}

fn normalize_message(message: &str) -> NormalizedMessage {
    for (source, _) in BUILTIN_TEMPLATES {
        if let Some(arguments) = match_template(source, message) {
            return NormalizedMessage {
                source: (*source).to_string(),
                arguments,
            };
        }
    }
    NormalizedMessage {
        source: message.to_string(),
        arguments: Vec::new(),
    }
}

fn match_template(template: &str, message: &str) -> Option<Vec<String>> {
    let (prefix, suffix) = template.split_once("{}")?;
    let rest = message.strip_prefix(prefix)?;
    if suffix.is_empty() {
        return Some(vec![rest.to_string()]);
    }
    let index = rest.find(suffix)?;
    if index + suffix.len() != rest.len() {
        return None;
    }
    Some(vec![rest[..index].to_string()])
}

fn restore_template(template: &str, arguments: &[String]) -> String {
    let mut restored = template.to_string();
    for argument in arguments {
        restored = restored.replacen("{}", argument, 1);
    }
    restored
}

/// 内置翻译仅作为数据库翻译尚未生成时的兜底，数据库启用项始终优先。
pub fn builtin_translation(message: &str) -> Option<String> {
    BUILTIN_TRANSLATIONS
        .iter()
        .find_map(|(source, target)| (*source == message).then(|| (*target).to_string()))
        .or_else(|| {
            BUILTIN_TEMPLATES.iter().find_map(|(source, target)| {
                match_template(source, message)
                    .map(|arguments| restore_template(target, &arguments))
            })
        })
}

fn cache_key(target_language: &str, source: &str) -> String {
    format!("{target_language}\0{source}")
}

fn source_hash(source: &str, target_language: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(SOURCE_LANGUAGE.as_bytes());
    hasher.update([0]);
    hasher.update(target_language.as_bytes());
    hasher.update([0]);
    hasher.update(source.as_bytes());
    format!("{:x}", hasher.finalize())
}
#[derive(Default)]
pub struct TranslationCache {
    entries: RwLock<HashMap<String, String>>,
    /// 已登记的全部原文（含 pending / failed / disabled），用于避免动态消息反复查库。
    sources: RwLock<HashSet<String>>,
    inflight: RwLock<HashSet<String>>,
}

impl TranslationCache {
    pub async fn get(&self, target_language: &str, source: &str) -> Option<String> {
        self.entries
            .read()
            .await
            .get(&cache_key(target_language, source))
            .cloned()
    }

    async fn put(&self, target_language: &str, source: &str, translated: String) {
        let key = cache_key(target_language, source);
        self.sources.write().await.insert(key.clone());
        self.entries.write().await.insert(key, translated);
    }

    async fn register_source(&self, target_language: &str, source: &str) {
        self.sources
            .write()
            .await
            .insert(cache_key(target_language, source));
    }

    async fn has_source(&self, target_language: &str, source: &str) -> bool {
        self.sources
            .read()
            .await
            .contains(&cache_key(target_language, source))
    }

    async fn remove_translation(&self, target_language: &str, source: &str) {
        self.entries
            .write()
            .await
            .remove(&cache_key(target_language, source));
    }

    async fn remove(&self, target_language: &str, source: &str) {
        let key = cache_key(target_language, source);
        self.entries.write().await.remove(&key);
        self.sources.write().await.remove(&key);
    }

    async fn replace_all(&self, entries: HashMap<String, String>, sources: HashSet<String>) {
        *self.entries.write().await = entries;
        *self.sources.write().await = sources;
    }

    pub async fn len(&self) -> u64 {
        self.entries.read().await.len() as u64
    }

    async fn claim(&self, key: String) -> bool {
        self.inflight.write().await.insert(key)
    }

    async fn release(&self, key: String) {
        self.inflight.write().await.remove(&key);
    }
}
#[derive(Debug, Serialize, ToSchema)]
pub struct TranslationView {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub source_text: String,
    pub source_language: String,
    pub target_language: String,
    pub translated_text: Option<String>,
    /// pending、translated 或 failed。
    pub status: String,
    pub provider: Option<String>,
    pub last_error: String,
    pub enabled: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct CreateTranslationRequest {
    /// 中文原文或包含 {} 占位符的稳定模板。
    #[schema(required = true, min_length = 1, max_length = 4000)]
    pub source_text: String,
    /// 人工译文；留空时状态为 pending。
    #[schema(max_length = 8000)]
    pub translated_text: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// 目标语言
    #[serde(default = "default_target_language")]
    #[schema(required = true, min_length = 1, max_length = 16)]
    pub target_language: String,
}

impl ValidateRequest for CreateTranslationRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        validate_target_language(&self.target_language)?;
        validate_source(&self.source_text)?;
        clean_translation(self.translated_text.clone())?;
        Ok(())
    }
}

#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
#[validate_request(manual)]
pub struct UpdateTranslationRequest {
    /// 人工译文；传空字符串时恢复为 pending。
    #[schema(max_length = 8000)]
    pub translated_text: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

impl ValidateRequest for UpdateTranslationRequest {
    fn validate_request(&self) -> AppResult<()> {
        self.validate_schema()?;
        clean_translation(self.translated_text.clone())?;
        Ok(())
    }
}

#[derive(Debug, Deserialize, IntoParams, ToSchema, axboot_api_macro::ValidateRequest)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct TranslationQuery {
    /// 翻译状态
    #[param(max_length = 16)]
    pub status: Option<String>,
    /// 目标语言
    #[param(max_length = 16)]
    pub target_language: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TranslationOverview {
    pub total: u64,
    pub pending: u64,
    pub translated: u64,
    pub failed: u64,
    pub enabled: u64,
    pub cached: u64,
    pub auto_translate: bool,
    pub provider_ready: bool,
    pub base_url: String,
    pub model: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TranslationBatchResult {
    pub translated: u64,
    pub failed: u64,
}

fn default_enabled() -> bool {
    true
}

fn default_target_language() -> String {
    TARGET_LANGUAGE.to_string()
}

fn validate_target_language(language: &str) -> AppResult<()> {
    if language == TARGET_LANGUAGE {
        Ok(())
    } else {
        Err(AppError::Validation("目前仅支持翻译为英文".to_string()))
    }
}

fn validate_source(source: &str) -> AppResult<String> {
    if source.trim().is_empty() || source.chars().count() > MAX_SOURCE_LENGTH {
        return Err(AppError::Validation(format!(
            "翻译原文不能为空且不能超过 {MAX_SOURCE_LENGTH} 字"
        )));
    }
    Ok(normalize_message(source).source)
}

fn clean_translation(value: Option<String>) -> AppResult<Option<String>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim().to_string();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > MAX_TRANSLATION_LENGTH {
        return Err(AppError::Validation(format!(
            "译文不能超过 {MAX_TRANSLATION_LENGTH} 字"
        )));
    }
    Ok(Some(value))
}

type TranslationRow = (
    i64,
    String,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    String,
    bool,
    NaiveDateTime,
    NaiveDateTime,
);

fn row_to_view(row: TranslationRow) -> TranslationView {
    let (
        id,
        source_text,
        source_language,
        target_language,
        translated_text,
        status,
        provider,
        last_error,
        enabled,
        created_at,
        updated_at,
    ) = row;
    TranslationView {
        id,
        source_text,
        source_language,
        target_language,
        translated_text,
        status,
        provider,
        last_error,
        enabled,
        created_at,
        updated_at,
    }
}

const SELECT_TRANSLATION: &str = "SELECT id, source_text, source_language, target_language, \
     translated_text, status, provider, last_error, enabled, created_at, updated_at \
     FROM public.i18n_translations";

pub async fn list_translations(
    pool: &PgPool,
    page_query: &PageQuery,
    query: &TranslationQuery,
) -> AppResult<Page<TranslationView>> {
    let keyword = page_query.keyword_trimmed().unwrap_or("");
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if status.is_some_and(|value| !matches!(value, "pending" | "translated" | "failed")) {
        return Err(AppError::Validation("无效的翻译状态".to_string()));
    }
    let target_language = query
        .target_language
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(language) = target_language {
        validate_target_language(language)?;
    }

    let total = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM public.i18n_translations \
         WHERE ($1 = '' OR source_text ILIKE '%' || $1 || '%' OR translated_text ILIKE '%' || $1 || '%') \
           AND ($2::text IS NULL OR status = $2) \
           AND ($3::text IS NULL OR target_language = $3) \
           AND ($4::boolean IS NULL OR enabled = $4)",
    )
    .bind(keyword)
    .bind(status)
    .bind(target_language)
    .bind(query.enabled)
    .fetch_one(pool)
    .await? as u64;

    let sort_column = match page_query.sort_by.as_deref() {
        Some("source_text") => "source_text",
        Some("status") => "status",
        Some("created_at") => "created_at",
        _ => "updated_at",
    };
    let sort_order = if page_query.sort_order.as_deref() == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };
    let page = page_query.page();
    let page_size = page_query.page_size();
    let offset = page
        .saturating_sub(1)
        .saturating_mul(page_size)
        .min(i64::MAX as u64) as i64;
    let sql = format!(
        "{SELECT_TRANSLATION} \
         WHERE ($1 = '' OR source_text ILIKE '%' || $1 || '%' OR translated_text ILIKE '%' || $1 || '%') \
           AND ($2::text IS NULL OR status = $2) \
           AND ($3::text IS NULL OR target_language = $3) \
           AND ($4::boolean IS NULL OR enabled = $4) \
         ORDER BY {sort_column} {sort_order}, id DESC LIMIT $5 OFFSET $6"
    );
    // sort_column 与 sort_order 均来自上方白名单，不接受客户端原始 SQL 片段。
    let rows = sqlx::query_as::<_, TranslationRow>(sqlx::AssertSqlSafe(sql))
        .bind(keyword)
        .bind(status)
        .bind(target_language)
        .bind(query.enabled)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    Ok(Page::new(
        rows.into_iter().map(row_to_view).collect(),
        total,
    ))
}

pub async fn get_translation(pool: &PgPool, id: i64) -> AppResult<TranslationView> {
    let row = sqlx::query_as::<_, TranslationRow>(
        "SELECT id, source_text, source_language, target_language, translated_text, \
         status, provider, last_error, enabled, created_at, updated_at \
         FROM public.i18n_translations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("翻译项不存在".to_string()))?;
    Ok(row_to_view(row))
}

pub async fn create_translation(
    pool: &PgPool,
    cache: &TranslationCache,
    request: CreateTranslationRequest,
) -> AppResult<TranslationView> {
    validate_target_language(&request.target_language)?;
    let source = validate_source(&request.source_text)?;
    let translated = clean_translation(request.translated_text)?;
    let status = if translated.is_some() {
        "translated"
    } else {
        "pending"
    };
    let provider = translated.as_ref().map(|_| "manual");
    let id = idgen::next_id();
    sqlx::query(
        "INSERT INTO public.i18n_translations \
         (id, source_hash, source_text, target_language, translated_text, status, provider, enabled) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(source_hash(&source, &request.target_language))
    .bind(&source)
    .bind(&request.target_language)
    .bind(&translated)
    .bind(status)
    .bind(provider)
    .bind(request.enabled)
    .execute(pool)
    .await
    .map_err(|error| map_duplicate(error, "翻译项已存在"))?;

    let view = get_translation(pool, id).await?;
    sync_cache_entry(cache, &view).await;
    Ok(view)
}

pub async fn update_translation(
    pool: &PgPool,
    cache: &TranslationCache,
    id: i64,
    request: UpdateTranslationRequest,
) -> AppResult<TranslationView> {
    let translated = clean_translation(request.translated_text)?;
    let status = if translated.is_some() {
        "translated"
    } else {
        "pending"
    };
    let provider = translated.as_ref().map(|_| "manual");
    sqlx::query(
        "UPDATE public.i18n_translations SET translated_text=$2, status=$3, provider=$4, \
         last_error='', enabled=$5, updated_at=CURRENT_TIMESTAMP WHERE id=$1",
    )
    .bind(id)
    .bind(&translated)
    .bind(status)
    .bind(provider)
    .bind(request.enabled)
    .execute(pool)
    .await?;
    let view = get_translation(pool, id).await?;
    sync_cache_entry(cache, &view).await;
    Ok(view)
}

pub async fn delete_translation(pool: &PgPool, cache: &TranslationCache, id: i64) -> AppResult<()> {
    let deleted = sqlx::query_as::<_, (String, String)>(
        "DELETE FROM public.i18n_translations WHERE id=$1 \
         RETURNING source_text, target_language",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("翻译项不存在".to_string()))?;
    cache.remove(&deleted.1, &deleted.0).await;
    Ok(())
}

async fn sync_cache_entry(cache: &TranslationCache, view: &TranslationView) {
    cache
        .register_source(&view.target_language, &view.source_text)
        .await;
    if view.enabled && view.status == "translated" {
        if let Some(translated) = view
            .translated_text
            .as_ref()
            .filter(|text| !text.is_empty())
        {
            cache
                .put(&view.target_language, &view.source_text, translated.clone())
                .await;
            return;
        }
    }
    cache
        .remove_translation(&view.target_language, &view.source_text)
        .await;
}

pub async fn reload_cache(pool: &PgPool, cache: &TranslationCache) -> AppResult<u64> {
    let rows = sqlx::query_as::<_, (String, String, Option<String>, String, bool)>(
        "SELECT source_text, target_language, translated_text, status, enabled \
         FROM public.i18n_translations",
    )
    .fetch_all(pool)
    .await?;
    let mut entries = HashMap::new();
    let mut sources = HashSet::with_capacity(rows.len());
    for (source, target, translated, status, enabled) in rows {
        let key = cache_key(&target, &source);
        sources.insert(key.clone());
        if enabled && status == "translated" {
            if let Some(translated) = translated.filter(|text| !text.is_empty()) {
                entries.insert(key, translated);
            }
        }
    }
    let count = entries.len() as u64;
    cache.replace_all(entries, sources).await;
    Ok(count)
}

pub async fn seed_builtin_entries(pool: &PgPool) -> AppResult<usize> {
    let sources = BUILTIN_TRANSLATIONS
        .iter()
        .map(|(source, _)| *source)
        .chain(BUILTIN_TEMPLATES.iter().map(|(source, _)| *source))
        .collect::<Vec<_>>();
    let ids = sources.iter().map(|_| idgen::next_id()).collect::<Vec<_>>();
    let hashes = sources
        .iter()
        .map(|source| source_hash(source, TARGET_LANGUAGE))
        .collect::<Vec<_>>();
    let source_texts = sources.into_iter().map(str::to_string).collect::<Vec<_>>();
    let target_languages = vec![TARGET_LANGUAGE.to_string(); source_texts.len()];
    let result = sqlx::query(
        "INSERT INTO public.i18n_translations \
         (id, source_hash, source_text, target_language) \
         SELECT id, source_hash, source_text, target_language \
         FROM UNNEST($1::bigint[], $2::text[], $3::text[], $4::text[]) \
              AS t(id, source_hash, source_text, target_language) \
         ON CONFLICT (source_hash, source_language, target_language) DO NOTHING",
    )
    .bind(ids)
    .bind(hashes)
    .bind(source_texts)
    .bind(target_languages)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() as usize)
}

pub async fn translation_overview(
    pool: &PgPool,
    cache: &TranslationCache,
    config: &I18nConfig,
) -> AppResult<TranslationOverview> {
    let row = sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(
        "SELECT COUNT(*), \
         COUNT(*) FILTER (WHERE status='pending'), \
         COUNT(*) FILTER (WHERE status='translated'), \
         COUNT(*) FILTER (WHERE status='failed'), \
         COUNT(*) FILTER (WHERE enabled) FROM public.i18n_translations",
    )
    .fetch_one(pool)
    .await?;
    Ok(TranslationOverview {
        total: row.0 as u64,
        pending: row.1 as u64,
        translated: row.2 as u64,
        failed: row.3 as u64,
        enabled: row.4 as u64,
        cached: cache.len().await,
        auto_translate: config.auto_translate,
        provider_ready: config.translation_provider_ready(),
        base_url: config.translation_base_url.clone(),
        model: config.translation_model.clone(),
        timeout_seconds: config.translation_timeout_seconds,
    })
}

struct EntryState {
    id: i64,
    status: String,
    enabled: bool,
    translated_text: Option<String>,
}

async fn find_entry(pool: &PgPool, source: &str, target: &str) -> AppResult<Option<EntryState>> {
    let hash = source_hash(source, target);
    let row = sqlx::query_as::<_, (i64, String, bool, Option<String>)>(
        "SELECT id, status, enabled, translated_text FROM public.i18n_translations \
         WHERE source_hash=$1 AND source_language=$2 AND target_language=$3",
    )
    .bind(&hash)
    .bind(SOURCE_LANGUAGE)
    .bind(target)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| EntryState {
        id: row.0,
        status: row.1,
        enabled: row.2,
        translated_text: row.3,
    }))
}

/// 响应消息入口：缓存优先，缺失项查库，未知动态消息走内置兜底。
pub async fn translate_message(
    pool: &PgPool,
    cache: &Arc<TranslationCache>,
    config: &I18nConfig,
    message: &str,
    target_language: &str,
) -> String {
    if target_language != TARGET_LANGUAGE {
        return message.to_string();
    }
    let normalized = normalize_message(message);
    if let Some(cached) = cache.get(target_language, &normalized.source).await {
        return restore_template(&cached, &normalized.arguments);
    }

    // 运行时只读取已登记翻译，不再把任意动态错误消息写入翻译表；
    // 未登记的动态消息直接走内置兜底，避免翻译表增长与重复查库。
    if !cache.has_source(target_language, &normalized.source).await {
        return builtin_translation(message).unwrap_or_else(|| message.to_string());
    }
    let state = match find_entry(pool, &normalized.source, target_language).await {
        Ok(Some(state)) => state,
        Ok(None) => return builtin_translation(message).unwrap_or_else(|| message.to_string()),
        Err(error) => {
            tracing::warn!(error = %error, "Failed to load translation entry");
            return builtin_translation(message).unwrap_or_else(|| message.to_string());
        }
    };
    if !state.enabled {
        return message.to_string();
    }
    if state.status == "translated" {
        if let Some(translated) = state
            .translated_text
            .as_ref()
            .filter(|text| !text.is_empty())
        {
            cache
                .put(target_language, &normalized.source, translated.clone())
                .await;
            return restore_template(translated, &normalized.arguments);
        }
    }
    if config.auto_translation_ready() && matches!(state.status.as_str(), "pending" | "failed") {
        spawn_background_translation(
            pool.clone(),
            Arc::new(config.clone()),
            cache.clone(),
            state.id,
            source_hash(&normalized.source, target_language),
        )
        .await;
    }
    builtin_translation(message).unwrap_or_else(|| message.to_string())
}

async fn spawn_background_translation(
    pool: PgPool,
    config: Arc<I18nConfig>,
    cache: Arc<TranslationCache>,
    id: i64,
    claim_key: String,
) {
    if !cache.claim(claim_key.clone()).await {
        return;
    }
    tokio::spawn(async move {
        if let Err(error) = translate_by_id_internal(&pool, &config, &cache, id).await {
            tracing::warn!(translation_id = id, error = %error, "Background translation failed");
        }
        cache.release(claim_key).await;
    });
}

pub async fn translate_one(
    pool: &PgPool,
    cache: &TranslationCache,
    config: &I18nConfig,
    id: i64,
) -> AppResult<TranslationView> {
    if !config.translation_provider_ready() {
        return Err(AppError::Validation(
            "AI 翻译接口未配置，请设置密钥、地址和模型".to_string(),
        ));
    }
    translate_by_id_internal(pool, config, cache, id).await?;
    get_translation(pool, id).await
}

async fn translate_by_id_internal(
    pool: &PgPool,
    config: &I18nConfig,
    cache: &TranslationCache,
    id: i64,
) -> AppResult<()> {
    let row = sqlx::query_as::<_, (String, String)>(
        "SELECT source_text, target_language FROM public.i18n_translations WHERE id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("翻译项不存在".to_string()))?;
    match request_ai_translation(config, &row.0, &row.1).await {
        Ok(translated) => {
            let enabled = sqlx::query_scalar::<_, bool>(
                "UPDATE public.i18n_translations SET translated_text=$2, status='translated', \
                 provider=$3, last_error='', updated_at=CURRENT_TIMESTAMP WHERE id=$1 RETURNING enabled",
            )
            .bind(id)
            .bind(&translated)
            .bind(AI_PROVIDER)
            .fetch_one(pool)
            .await?;
            if enabled {
                cache.put(&row.1, &row.0, translated).await;
            } else {
                cache.remove_translation(&row.1, &row.0).await;
            }
            Ok(())
        }
        Err(error) => {
            let detail = error.to_string().chars().take(1000).collect::<String>();
            let _ = sqlx::query(
                "UPDATE public.i18n_translations SET status='failed', last_error=$2, \
                 updated_at=CURRENT_TIMESTAMP WHERE id=$1",
            )
            .bind(id)
            .bind(&detail)
            .execute(pool)
            .await;
            Err(error)
        }
    }
}

pub async fn translate_pending(
    pool: &PgPool,
    cache: &Arc<TranslationCache>,
    config: &I18nConfig,
    limit: u64,
) -> AppResult<TranslationBatchResult> {
    if !config.translation_provider_ready() {
        return Err(AppError::Validation(
            "AI 翻译接口未配置，请设置密钥、地址和模型".to_string(),
        ));
    }
    let limit = limit.clamp(1, 100) as i64;
    let ids = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM public.i18n_translations \
         WHERE enabled AND status IN ('pending','failed') \
         ORDER BY updated_at, id LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut tasks = tokio::task::JoinSet::new();
    let mut translated = 0;
    let mut failed = 0;
    for id in ids {
        let pool = pool.clone();
        let config = Arc::new(config.clone());
        let cache = cache.clone();
        tasks.spawn(async move { translate_by_id_internal(&pool, &config, &cache, id).await });
        if tasks.len() >= 3 {
            match tasks.join_next().await {
                Some(Ok(Ok(()))) => translated += 1,
                Some(Ok(Err(error))) => {
                    failed += 1;
                    tracing::warn!(error = %error, "Batch translation failed");
                }
                Some(Err(error)) => {
                    failed += 1;
                    tracing::warn!(error = %error, "Batch translation task failed");
                }
                None => {}
            }
        }
    }
    while let Some(result) = tasks.join_next().await {
        match result {
            Ok(Ok(())) => translated += 1,
            Ok(Err(error)) => {
                failed += 1;
                tracing::warn!(error = %error, "Batch translation failed");
            }
            Err(error) => {
                failed += 1;
                tracing::warn!(error = %error, "Batch translation task failed");
            }
        }
    }
    Ok(TranslationBatchResult { translated, failed })
}

static TRANSLATION_CLIENT: OnceLock<std::result::Result<reqwest::Client, String>> = OnceLock::new();

fn translation_client() -> AppResult<&'static reqwest::Client> {
    let client = TRANSLATION_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .build()
            .map_err(|error| error.to_string())
    });
    client
        .as_ref()
        .map_err(|error| AppError::internal(format!("create translation client: {error}")))
}

async fn request_ai_translation(
    config: &I18nConfig,
    source: &str,
    target_language: &str,
) -> AppResult<String> {
    let endpoint = format!(
        "{}/chat/completions",
        config.translation_base_url.trim_end_matches('/')
    );
    let response = translation_client()?
        .post(&endpoint)
        .timeout(Duration::from_secs(config.translation_timeout_seconds))
        .bearer_auth(&config.translation_api_key)
        .json(&serde_json::json!({
            "model": config.translation_model,
            "temperature": 0,
            "messages": [
                {
                    "role": "system",
                    "content": "You translate Simplified Chinese backend messages into concise English. Return only the translated text. Preserve every {} placeholder exactly once, and preserve IDs, codes, JSON fragments and line breaks. Do not add explanations or Markdown."
                },
                { "role": "user", "content": source }
            ]
        }))
        .send()
        .await
        .map_err(|error| AppError::internal(format!("translation request: {error}")))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| AppError::internal(format!("translation response: {error}")))?;
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| body.clone());
        let detail = detail.chars().take(500).collect::<String>();
        return Err(AppError::internal(format!(
            "translation provider returned {status}: {detail}"
        )));
    }
    let value: Value = serde_json::from_str(&body)
        .map_err(|error| AppError::internal(format!("invalid translation response: {error}")))?;
    parse_ai_translation(value, source, target_language)
}

fn parse_ai_translation(value: Value, source: &str, target_language: &str) -> AppResult<String> {
    validate_target_language(target_language)?;
    let translated = value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .or_else(|| value.pointer("/choices/0/text").and_then(Value::as_str))
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| AppError::internal("translation response has no text".to_string()))?
        .to_string();
    if translated.chars().count() > MAX_TRANSLATION_LENGTH {
        return Err(AppError::internal(
            "translation response is too long".to_string(),
        ));
    }
    if translated.matches("{}").count() != source.matches("{}").count() {
        return Err(AppError::internal(
            "translation response lost {} placeholders".to_string(),
        ));
    }
    Ok(translated)
}

fn map_duplicate(error: sqlx::Error, message: &str) -> AppError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.is_unique_violation() {
            return AppError::Validation(message.to_string());
        }
    }
    error.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_dynamic_messages_and_restores_values() {
        let normalized = normalize_message("密码错误次数过多，账号已锁定 12 分钟");
        assert_eq!(normalized.source, "密码错误次数过多，账号已锁定 {} 分钟");
        assert_eq!(normalized.arguments, vec!["12"]);
        assert_eq!(
            restore_template(
                "Too many failed password attempts. Account locked for {} minute(s).",
                &normalized.arguments
            ),
            "Too many failed password attempts. Account locked for 12 minute(s)."
        );
    }

    #[test]
    fn builtin_templates_use_the_actual_lock_duration() {
        assert_eq!(
            builtin_translation("密码错误次数过多，账号已锁定 9 分钟").as_deref(),
            Some("Too many failed password attempts. Account locked for 9 minute(s).")
        );
    }

    #[tokio::test]
    async fn cache_tracks_registered_sources_separately_from_translations() {
        let cache = TranslationCache::default();
        assert!(!cache.has_source(TARGET_LANGUAGE, "稳定文案").await);

        cache.register_source(TARGET_LANGUAGE, "稳定文案").await;
        assert!(cache.has_source(TARGET_LANGUAGE, "稳定文案").await);
        assert!(cache.get(TARGET_LANGUAGE, "稳定文案").await.is_none());

        cache
            .put(TARGET_LANGUAGE, "稳定文案", "Stable message".to_string())
            .await;
        assert_eq!(
            cache.get(TARGET_LANGUAGE, "稳定文案").await.as_deref(),
            Some("Stable message")
        );

        cache.remove_translation(TARGET_LANGUAGE, "稳定文案").await;
        assert!(cache.has_source(TARGET_LANGUAGE, "稳定文案").await);
        assert!(cache.get(TARGET_LANGUAGE, "稳定文案").await.is_none());

        cache.remove(TARGET_LANGUAGE, "稳定文案").await;
        assert!(!cache.has_source(TARGET_LANGUAGE, "稳定文案").await);
    }

    #[test]
    fn parses_ai_compatible_response_and_checks_placeholders() {
        let response = serde_json::json!({
            "choices": [{"message": {"content": "Account locked for {} minutes."}}]
        });
        assert_eq!(
            parse_ai_translation(response, "账号已锁定 {} 分钟", TARGET_LANGUAGE).unwrap(),
            "Account locked for {} minutes."
        );
        let invalid = serde_json::json!({
            "choices": [{"message": {"content": "Account locked."}}]
        });
        assert!(parse_ai_translation(invalid, "账号已锁定 {} 分钟", TARGET_LANGUAGE).is_err());
    }
}
