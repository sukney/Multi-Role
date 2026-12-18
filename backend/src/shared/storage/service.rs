use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::idgen::next_id;
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::ValidateRequest;
use crate::shared::settings::{get_effective_raw, SettingView};
use crate::shared::storage::config::{StorageConfig, StorageSnapshot, CATEGORY};
use crate::shared::storage::provider::{ObjectHead, StorageProvider};
use crate::shared::storage::signing::{CompletePart, SignedUpload, UploadedPart};
use sea_orm::{
    ConnectionTrait, DbBackend, FromQueryResult, QueryResult, Statement, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use utoipa::{IntoParams, ToSchema};

const SESSION_TTL_HOURS: i64 = 24;
const UPLOADS_PER_MINUTE: u32 = 20;
/// 文件列表精确总数的缓存时长：COUNT 是翻页里最贵的一步，条件不变就复用结果。
const COUNT_CACHE_TTL: Duration = Duration::from_secs(30);
/// 缓存条目上限，超限时清掉过期项，避免无界增长。
const COUNT_CACHE_CAPACITY: usize = 512;

type CountCache = Mutex<HashMap<String, (Instant, u64)>>;

static COUNT_CACHE: OnceLock<CountCache> = OnceLock::new();
/// 文件记录增删后让所有已缓存的计数立即失效（比等 TTL 过期更准确）。
static COUNT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn invalidate_count_cache() {
    COUNT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

fn cached_total(key: &str) -> Option<u64> {
    let cache = COUNT_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()?;
    cache
        .get(key)
        .filter(|(created, _)| created.elapsed() < COUNT_CACHE_TTL)
        .map(|(_, total)| *total)
}

fn store_total(key: String, total: u64) {
    let Ok(mut cache) = COUNT_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    else {
        return;
    };
    if cache.len() >= COUNT_CACHE_CAPACITY {
        cache.retain(|_, (created, _)| created.elapsed() < COUNT_CACHE_TTL);
        if cache.len() >= COUNT_CACHE_CAPACITY {
            cache.clear();
        }
    }
    cache.insert(key, (Instant::now(), total));
}

struct UploadRate {
    window_started: Instant,
    count: u32,
}

static UPLOAD_RATES: OnceLock<Mutex<HashMap<i64, UploadRate>>> = OnceLock::new();

fn reserve_upload(uploader_id: i64) -> AppResult<()> {
    let mut rates = UPLOAD_RATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| AppError::internal("上传频率限制状态异常"))?;
    let now = Instant::now();
    let rate = rates.entry(uploader_id).or_insert(UploadRate {
        window_started: now,
        count: 0,
    });
    if now.duration_since(rate.window_started) >= Duration::from_secs(60) {
        rate.window_started = now;
        rate.count = 0;
    }
    if rate.count >= UPLOADS_PER_MINUTE {
        return Err(AppError::Validation("上传过于频繁，请一分钟后再试".into()));
    }
    rate.count += 1;
    Ok(())
}

fn release_upload(uploader_id: i64) {
    if let Ok(mut rates) = UPLOAD_RATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        if let Some(rate) = rates.get_mut(&uploader_id) {
            rate.count = rate.count.saturating_sub(1);
        }
    }
}
const ALLOWED_MIME: &[&str] = &[
    "image/jpeg",
    "image/png",
    "image/gif",
    "image/webp",
    "image/svg+xml",
    "image/bmp",
    "application/pdf",
    "text/plain",
    "text/csv",
    "text/markdown",
    "application/json",
    "application/xml",
    "application/zip",
    "application/x-zip-compressed",
    "application/x-rar-compressed",
    "application/x-7z-compressed",
    "application/msword",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.ms-excel",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.ms-powerpoint",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "audio/mpeg",
    "audio/mp4",
    "audio/wav",
    "audio/ogg",
    "video/mp4",
    "video/webm",
    "video/quicktime",
];

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub id: String,
    pub uploader_id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
    pub etag: String,
    pub provider: String,
    pub bucket: String,
    pub status: String,
    pub created_at: chrono::NaiveDateTime,
    pub completed_at: Option<chrono::NaiveDateTime>,
}

#[derive(Debug, Clone, FromQueryResult)]
struct FileRecord {
    id: i64,
    uploader_id: i64,
    name: String,
    object_key: String,
    provider: String,
    bucket: String,
    endpoint: String,
    region: String,
    path_style: bool,
    mime: String,
    size: i64,
    sha256: String,
    etag: String,
    status: String,
    created_at: chrono::NaiveDateTime,
    completed_at: Option<chrono::NaiveDateTime>,
}

impl FileRecord {
    fn from_row(row: &QueryResult) -> AppResult<Self> {
        Self::from_query_result(row, "")
            .map_err(|error| AppError::internal(format!("文件元数据读取失败: {error}")))
    }

    fn view(&self) -> FileView {
        FileView {
            id: self.id.to_string(),
            uploader_id: self.uploader_id.to_string(),
            name: self.name.clone(),
            mime: self.mime.clone(),
            size: self.size as u64,
            sha256: self.sha256.clone(),
            etag: self.etag.clone(),
            provider: self.provider.clone(),
            bucket: self.bucket.clone(),
            status: self.status.clone(),
            created_at: self.created_at,
            completed_at: self.completed_at,
        }
    }

    fn snapshot(&self) -> StorageSnapshot {
        StorageSnapshot {
            provider: crate::shared::storage::config::ProviderKind::parse(&self.provider)
                .expect("数据库中的存储类型必须有效"),
            endpoint: self.endpoint.clone(),
            bucket: self.bucket.clone(),
            region: self.region.clone(),
            path_style: self.path_style,
        }
    }
}

#[derive(Debug, Clone, FromQueryResult)]
struct SessionRecord {
    id: i64,
    upload_id: String,
    mode: String,
    part_size: i64,
    total_parts: i32,
    status: String,
    expires_at: chrono::NaiveDateTime,
}

impl SessionRecord {
    fn from_row(row: &QueryResult) -> AppResult<Self> {
        Self::from_query_result(row, "")
            .map_err(|error| AppError::internal(format!("上传会话元数据读取失败: {error}")))
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateUploadRequest {
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub sha256: String,
}

impl ValidateRequest for CreateUploadRequest {
    fn validate_request(&self) -> AppResult<()> {
        validate_file_metadata(&self.name, self.size, &self.mime, &self.sha256)
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateUploadResponse {
    pub file: FileView,
    pub mode: String,
    pub part_size: u64,
    pub total_parts: u32,
    pub upload: SignedUpload,
    pub expires_at: chrono::NaiveDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignPartsRequest {
    pub part_numbers: Vec<u32>,
}

impl ValidateRequest for SignPartsRequest {
    fn validate_request(&self) -> AppResult<()> {
        if self.part_numbers.is_empty() || self.part_numbers.len() > 100 {
            return Err(AppError::Validation("每次最多签发 100 个分片".into()));
        }
        if self
            .part_numbers
            .iter()
            .any(|part| *part == 0 || *part > 10_000)
        {
            return Err(AppError::Validation(
                "分片编号必须在 1 到 10000 之间".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignPartsResponse {
    pub parts: BTreeMap<String, SignedUpload>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompleteUploadRequest {
    #[serde(default)]
    pub parts: Vec<CompletePart>,
    pub etag: Option<String>,
}

impl ValidateRequest for CompleteUploadRequest {
    fn validate_request(&self) -> AppResult<()> {
        if self.parts.len() > 10_000
            || self.parts.iter().any(|part| {
                part.part_number == 0 || part.part_number > 10_000 || part.etag.is_empty()
            })
        {
            return Err(AppError::Validation("完成分片参数无效".into()));
        }
        if let Some(etag) = &self.etag {
            if etag.len() > 255 {
                return Err(AppError::Validation("ETag 过长".into()));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RenameFileRequest {
    pub name: String,
}

impl ValidateRequest for RenameFileRequest {
    fn validate_request(&self) -> AppResult<()> {
        validate_name(&self.name)
    }
}

#[derive(Debug, Deserialize, IntoParams, ToSchema, axboot_api_macro::ValidateRequest)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct FileListQuery {
    #[serde(default = "default_page")]
    pub page: u64,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
    pub keyword: Option<String>,
    pub provider: Option<String>,
    pub mime: Option<String>,
    pub status: Option<String>,
}

fn default_page() -> u64 {
    1
}
fn default_page_size() -> u64 {
    20
}

impl FileListQuery {
    pub fn pagination(&self) -> PageQuery {
        PageQuery {
            page: self.page,
            page_size: self.page_size,
            all: false,
            sort_by: None,
            sort_order: None,
            filters: None,
            keyword: self.keyword.clone(),
        }
    }
}

#[derive(Debug, Deserialize, IntoParams, ToSchema, axboot_api_macro::ValidateRequest)]
#[into_params(parameter_in = Query)]
pub struct DownloadQuery {
    /// 使用内联响应，供图片或 PDF 预览；默认触发附件下载。
    #[serde(default)]
    pub inline: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadSessionView {
    pub id: String,
    pub file: FileView,
    pub mode: String,
    pub part_size: u64,
    pub total_parts: u32,
    pub uploaded_parts: Vec<UploadedPart>,
    pub upload: Option<SignedUpload>,
    pub expires_at: chrono::NaiveDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageTestResult {
    pub success: bool,
    pub provider: String,
}

fn validate_name(name: &str) -> AppResult<()> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 255
        || name.contains(['\\', '/', '\0'])
        || name == "."
        || name == ".."
    {
        return Err(AppError::Validation(
            "文件名必须为 1–255 个字符，且不能包含路径分隔符".into(),
        ));
    }
    Ok(())
}

fn validate_file_metadata(name: &str, size: u64, mime: &str, sha256: &str) -> AppResult<()> {
    validate_name(name)?;
    if size == 0 {
        return Err(AppError::Validation("不能上传空文件".into()));
    }
    let mime = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !ALLOWED_MIME.contains(&mime.as_str()) {
        return Err(AppError::Validation("不支持该文件类型".into()));
    }
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AppError::Validation(
            "SHA-256 必须是 64 位十六进制字符串".into(),
        ));
    }
    Ok(())
}

fn validate_object_key(key: &str) -> AppResult<()> {
    if key.is_empty()
        || key.len() > 1000
        || key.contains('\\')
        || key
            .split('/')
            .any(|segment| segment == ".." || segment.contains('\0'))
    {
        return Err(AppError::Validation("对象 key 无效".into()));
    }
    Ok(())
}

async fn raw_config_for(state: &AppState) -> AppResult<StorageConfig> {
    let view = match get_effective_raw(&state.public_db, CATEGORY, None).await {
        Ok(view) => view,
        Err(AppError::NotFound(_)) => SettingView {
            category: CATEGORY.into(),
            config: Value::Object(Default::default()),
            effective_config: crate::shared::storage::config::defaults(),
            updated_at: chrono::Utc::now().naive_utc(),
        },
        Err(error) => return Err(error),
    };
    StorageConfig::from_effective(&view, &state.config.credential_encryption_key)
}

pub async fn config_for(state: &AppState) -> AppResult<StorageConfig> {
    let config = raw_config_for(state).await?;
    if !config.enabled {
        return Err(AppError::Validation(
            "对象存储尚未启用，请先在设置中配置并启用".into(),
        ));
    }
    Ok(config)
}

pub async fn test_storage(state: &AppState) -> AppResult<StorageTestResult> {
    let config = config_for(state).await?;
    StorageProvider::new(config.clone())?
        .test_connection()
        .await?;
    Ok(StorageTestResult {
        success: true,
        provider: config.provider.as_str().into(),
    })
}

pub async fn create_upload(
    state: &AppState,
    uploader_id: i64,
    request: CreateUploadRequest,
) -> AppResult<CreateUploadResponse> {
    request.validate_request()?;
    reserve_upload(uploader_id)?;
    // 新增记录会影响列表总数，立即让计数缓存整体失效。
    invalidate_count_cache();
    let result = create_upload_inner(state, uploader_id, request).await;
    if result.is_err() {
        release_upload(uploader_id);
    }
    result
}

async fn create_upload_inner(
    state: &AppState,
    uploader_id: i64,
    request: CreateUploadRequest,
) -> AppResult<CreateUploadResponse> {
    let config = config_for(state).await?;
    if request.size > config.max_file_size {
        return Err(AppError::Validation("文件大小超过配置上限".into()));
    }
    let mime = request
        .mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let extension = match mime.as_str() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "image/bmp" => "bmp",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/markdown" => "md",
        "application/json" => "json",
        "application/xml" => "xml",
        "application/zip" | "application/x-zip-compressed" => "zip",
        "application/x-rar-compressed" => "rar",
        "application/x-7z-compressed" => "7z",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        _ => "bin",
    };
    let now = chrono::Utc::now().naive_utc();
    let prefix = "platform".to_string();
    let key = format!(
        "{prefix}/user/{uploader_id}/{}/{}.{}",
        now.format("%Y/%m"),
        uuid::Uuid::new_v4(),
        extension
    );
    validate_object_key(&key)?;
    let multipart = request.size > config.multipart_threshold;
    let part_size = if multipart {
        config.part_size
    } else {
        request.size
    };
    let total_parts = if multipart {
        request.size.div_ceil(part_size) as u32
    } else {
        1
    };
    let provider = StorageProvider::new(config.clone())?;
    let upload_id = if multipart {
        provider.initiate(&key, &mime).await?
    } else {
        String::new()
    };
    let file_id = next_id();
    let snapshot = config.snapshot();
    let txn = state.public_db.begin().await?;
    let result: AppResult<CreateUploadResponse> = async {
        let file_values: Vec<sea_orm::Value> = vec![file_id.into(), uploader_id.into(), request.name.trim().into(), key.clone().into(), snapshot.provider.as_str().into(), snapshot.bucket.into(), snapshot.endpoint.into(), snapshot.region.into(), snapshot.path_style.into(), mime.clone().into(), request.size.into(), request.sha256.to_ascii_lowercase().into()];
        txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "INSERT INTO public.files (id,uploader_id,name,object_key,provider,bucket,endpoint,region,path_style,mime,size,sha256,status) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,'uploading')",
            file_values)).await?;
        let session_values: Vec<sea_orm::Value> = vec![next_id().into(), file_id.into(), uploader_id.into(), upload_id.clone().into(), if multipart { "multipart" } else { "single" }.into(), part_size.into(), (total_parts as i32).into(), (now + chrono::Duration::hours(SESSION_TTL_HOURS)).into()];
        txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "INSERT INTO public.file_upload_sessions (id,file_id,uploader_id,upload_id,mode,part_size,total_parts,parts,expires_at) VALUES ($1,$2,$3,$4,$5,$6,$7,'[]'::jsonb,$8)",
            session_values)).await?;
        let upload = if multipart { provider.presign_part(&key, &upload_id, 1)? } else { provider.presign_put(&key, &mime, request.size)? };
        let file = get_record(&txn, file_id).await?;
        Ok(CreateUploadResponse { file: file.view(), mode: if multipart { "multipart" } else { "single" }.into(), part_size, total_parts, upload, expires_at: now + chrono::Duration::hours(SESSION_TTL_HOURS) })
    }.await;
    match result {
        Ok(response) => {
            if let Err(error) = txn.commit().await {
                if multipart {
                    if let Err(cleanup_error) = provider.abort(&key, &upload_id).await {
                        tracing::warn!(
                            file_id,
                            error = %crate::shared::errors::redact_sensitive(&cleanup_error.to_string()),
                            "上传会话创建失败，云端分片清理失败"
                        );
                    }
                }
                return Err(error.into());
            }
            Ok(response)
        }
        Err(error) => {
            let _ = txn.rollback().await;
            if multipart {
                let _ = provider.abort(&key, &upload_id).await;
            }
            Err(error)
        }
    }
}

async fn get_record<C: ConnectionTrait>(conn: &C, id: i64) -> AppResult<FileRecord> {
    let row = conn.query_one_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "SELECT id,uploader_id,name,object_key,provider,bucket,endpoint,region,path_style,mime,size,sha256,etag,status,created_at,completed_at FROM public.files WHERE id=$1 AND status <> 'deleted'", vec![id.into()])).await?;
    match row {
        Some(row) => FileRecord::from_row(&row),
        None => Err(AppError::NotFound("文件不存在".into())),
    }
}

async fn get_session<C: ConnectionTrait>(conn: &C, file_id: i64) -> AppResult<SessionRecord> {
    let row = conn.query_one_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "SELECT id,upload_id,mode,part_size,total_parts,status,expires_at FROM public.file_upload_sessions WHERE file_id=$1", vec![file_id.into()])).await?;
    match row {
        Some(row) => SessionRecord::from_row(&row),
        None => Err(AppError::NotFound("上传会话不存在".into())),
    }
}

async fn lock_record<C: ConnectionTrait>(conn: &C, id: i64) -> AppResult<()> {
    conn.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT id FROM public.files WHERE id=$1 FOR UPDATE",
        vec![id.into()],
    ))
    .await?
    .ok_or_else(|| AppError::NotFound("文件不存在".into()))?;
    Ok(())
}

async fn provider_for_record(state: &AppState, record: &FileRecord) -> AppResult<StorageProvider> {
    // 停用存储或切换 provider 后，已有文件仍按自身快照访问。
    let config = raw_config_for(state).await?;
    Ok(StorageProvider::new(
        config.with_snapshot(&record.snapshot())?,
    )?)
}

fn validate_part_set(parts: &[CompletePart], total_parts: u32) -> AppResult<()> {
    if parts.len() != total_parts as usize
        || parts
            .iter()
            .enumerate()
            .any(|(index, part)| part.part_number != index as u32 + 1)
    {
        return Err(AppError::Validation("分片数量或编号不完整".into()));
    }
    Ok(())
}

fn expected_part_size(record: &FileRecord, session: &SessionRecord, part_number: u32) -> u64 {
    if part_number == session.total_parts as u32 {
        record.size as u64 - session.part_size as u64 * (session.total_parts as u64 - 1)
    } else {
        session.part_size as u64
    }
}

fn validate_completed_head(
    record: &FileRecord,
    head: &ObjectHead,
    client_etag: Option<&str>,
) -> AppResult<String> {
    if head.size != record.size as u64 {
        return Err(AppError::Validation("云端对象大小与上传声明不一致".into()));
    }
    if let Some(actual) = &head.content_type {
        let actual = actual
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !actual.is_empty() && actual != record.mime {
            return Err(AppError::Validation(
                "云端对象 MIME 与上传声明不一致".into(),
            ));
        }
    }
    if let Some(client_etag) = client_etag {
        let client_etag = client_etag.trim_matches('"');
        let server_etag = head.etag.as_deref().unwrap_or_default().trim_matches('"');
        if client_etag != server_etag {
            return Err(AppError::Validation("单文件 ETag 与云端对象不一致".into()));
        }
    }
    Ok(head
        .etag
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| client_etag.map(str::to_string))
        .unwrap_or_default())
}

async fn cleanup_upload_object(
    provider: &StorageProvider,
    record: &FileRecord,
    session: &SessionRecord,
) -> AppResult<()> {
    // 云端清理是尽力而为：MinIO 不可达、对象已不存在或鉴权失败都不能阻断本地
    // 记录的软删除/取消，否则文件管理里卡住的「上传中」记录会永远删不掉。
    // 残留对象等存储恢复后由运维按 object_key 清理，这里只留告警日志。
    if session.mode == "multipart" && session.status == "active" {
        if let Err(error) = provider.abort(&record.object_key, &session.upload_id).await {
            tracing::warn!(key = %record.object_key, %error, "中止分片上传失败，继续本地清理");
        }
    }
    // 单传对象、已残留的完成对象以及失败会话都可能仍占用云端空间。
    if let Err(error) = provider
        .delete_snapshot(&record.object_key, &record.snapshot())
        .await
    {
        tracing::warn!(key = %record.object_key, %error, "删除云端对象失败，继续本地软删除");
    }
    Ok(())
}

/// 删除/取消/过期清理时的统一入口：连存储提供者都构造失败（配置缺失/解密失败）
/// 也不阻断本地状态变更，只跳过云端清理并告警。
async fn best_effort_cleanup(state: &AppState, record: &FileRecord, session: &SessionRecord) {
    match provider_for_record(state, record).await {
        Ok(provider) => {
            // cleanup_upload_object 内部已吞掉云端错误，这里再丢弃 Result 以符合 () 返回。
            let _ = cleanup_upload_object(&provider, record, session).await;
        }
        Err(error) => {
            tracing::warn!(file_id = record.id, %error, "构造存储提供者失败，跳过云端清理");
        }
    }
}

pub async fn sign_parts(
    state: &AppState,
    uploader_id: i64,
    file_id: i64,
    request: SignPartsRequest,
) -> AppResult<SignPartsResponse> {
    request.validate_request()?;
    let record = get_record(&state.public_db, file_id).await?;
    let session = get_session(&state.public_db, file_id).await?;
    if record.uploader_id != uploader_id
        || record.status != "uploading"
        || session.status != "active"
        || session.mode != "multipart"
    {
        return Err(AppError::Forbidden("只能续传本人当前活动的分片上传".into()));
    }
    if session.expires_at < chrono::Utc::now().naive_utc() {
        return Err(AppError::Validation("上传会话已过期".into()));
    }
    let provider = provider_for_record(state, &record).await?;
    let mut parts = BTreeMap::new();
    for part in request.part_numbers {
        if part > session.total_parts as u32 {
            return Err(AppError::Validation("分片编号超出文件分片范围".into()));
        }
        parts.insert(
            part.to_string(),
            provider.presign_part(&record.object_key, &session.upload_id, part)?,
        );
    }
    Ok(SignPartsResponse { parts })
}

pub async fn list_parts(
    state: &AppState,
    uploader_id: i64,
    file_id: i64,
) -> AppResult<UploadSessionView> {
    let record = get_record(&state.public_db, file_id).await?;
    let session = get_session(&state.public_db, file_id).await?;
    if record.uploader_id != uploader_id
        || record.status != "uploading"
        || session.status != "active"
    {
        return Err(AppError::Forbidden("只能查看本人当前活动的上传".into()));
    }
    if session.expires_at < chrono::Utc::now().naive_utc() {
        return Err(AppError::Validation("上传会话已过期".into()));
    }
    let provider = provider_for_record(state, &record).await?;
    let (uploaded_parts, upload) = if session.mode == "multipart" {
        (
            provider
                .list_parts(&record.object_key, &session.upload_id)
                .await?,
            None,
        )
    } else {
        (
            Vec::new(),
            Some(provider.presign_put(&record.object_key, &record.mime, record.size as u64)?),
        )
    };
    Ok(UploadSessionView {
        id: session.id.to_string(),
        file: record.view(),
        mode: session.mode,
        part_size: session.part_size as u64,
        total_parts: session.total_parts as u32,
        uploaded_parts,
        upload,
        expires_at: session.expires_at,
    })
}

pub async fn complete_upload(
    state: &AppState,
    uploader_id: i64,
    file_id: i64,
    request: CompleteUploadRequest,
) -> AppResult<FileView> {
    request.validate_request()?;
    invalidate_count_cache();
    let txn = state.public_db.begin().await?;
    lock_record(&txn, file_id).await?;
    let record = get_record(&txn, file_id).await?;
    let session = get_session(&txn, file_id).await?;
    if record.uploader_id != uploader_id {
        return Err(AppError::Forbidden("只能完成本人上传".into()));
    }
    // 提交成功但响应丢失时，客户端重试应直接拿到已完成文件。
    if record.status == "completed" {
        return Ok(record.view());
    }
    if record.status != "uploading" || session.status != "active" {
        return Err(AppError::Forbidden("只能完成本人当前活动的上传".into()));
    }
    if session.expires_at < chrono::Utc::now().naive_utc() {
        return Err(AppError::Validation("上传会话已过期".into()));
    }
    let provider = provider_for_record(state, &record).await?;
    let mut head = None;
    if session.mode == "multipart" {
        // 云端 Complete 已成功但数据库提交失败时，对象已经存在；
        // 重试通过 HEAD 恢复，不再依赖已失效的 uploadId。
        match provider
            .head_snapshot(&record.object_key, &record.snapshot())
            .await
        {
            Ok(existing) => head = Some(existing),
            Err(AppError::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
        if head.is_none() {
            let mut parts = request.parts.clone();
            parts.sort_by_key(|part| part.part_number);
            validate_part_set(&parts, session.total_parts as u32)?;
            let remote = provider
                .list_parts(&record.object_key, &session.upload_id)
                .await?;
            if remote.len() != parts.len()
                || remote.iter().zip(&parts).any(|(remote, local)| {
                    remote.part_number != local.part_number
                        || remote.etag != local.etag
                        || remote.size != expected_part_size(&record, &session, local.part_number)
                })
            {
                return Err(AppError::Validation("云端分片与客户端提交不一致".into()));
            }
            match provider
                .complete(&record.object_key, &session.upload_id, &parts)
                .await
            {
                Ok(()) => {
                    head = Some(
                        provider
                            .head_snapshot(&record.object_key, &record.snapshot())
                            .await?,
                    );
                }
                Err(complete_error) => {
                    // 请求超时不一定代表云端失败，再次 HEAD 判断是否已完成。
                    match provider
                        .head_snapshot(&record.object_key, &record.snapshot())
                        .await
                    {
                        Ok(existing) => head = Some(existing),
                        Err(AppError::NotFound(_)) => return Err(complete_error),
                        Err(_) => return Err(complete_error),
                    }
                }
            }
        }
    } else {
        if request.etag.as_deref().unwrap_or_default().is_empty() {
            return Err(AppError::Validation("单文件上传必须提供 ETag".into()));
        }
        head = Some(
            provider
                .head_snapshot(&record.object_key, &record.snapshot())
                .await?,
        );
    }
    let head = head.ok_or_else(|| AppError::Validation("云端对象不存在".into()))?;
    let etag = match validate_completed_head(
        &record,
        &head,
        if session.mode == "single" {
            request.etag.as_deref()
        } else {
            None
        },
    ) {
        Ok(etag) => etag,
        Err(error) => {
            if let Err(cleanup_error) = provider
                .delete_snapshot(&record.object_key, &record.snapshot())
                .await
            {
                tracing::warn!(
                    file_id,
                    error = %crate::shared::errors::redact_sensitive(&cleanup_error.to_string()),
                    "校验失败对象清理失败"
                );
            }
            return Err(error);
        }
    };
    let completed_at = chrono::Utc::now().naive_utc();
    let file_update = txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "UPDATE public.files SET status='completed',etag=$2,completed_at=$3 WHERE id=$1 AND status='uploading'",
        vec![file_id.into(), etag.clone().into(), completed_at.into()])).await?;
    if file_update.rows_affected() != 1 {
        return Err(AppError::Validation("文件状态已变化，请刷新后重试".into()));
    }
    let session_update = txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "UPDATE public.file_upload_sessions SET status='completed' WHERE file_id=$1 AND status='active'", vec![file_id.into()])).await?;
    if session_update.rows_affected() != 1 {
        return Err(AppError::Validation(
            "上传会话状态已变化，请刷新后重试".into(),
        ));
    }
    if let Err(error) = txn.commit().await {
        // 不删除已完成的云端对象；数据库回滚后可由重试从 HEAD 恢复。
        tracing::error!(
            file_id,
            error = %crate::shared::errors::redact_sensitive(&error.to_string()),
            "上传完成状态提交失败"
        );
        return Err(error.into());
    }
    Ok(get_record(&state.public_db, file_id).await?.view())
}

pub async fn cancel_upload(state: &AppState, uploader_id: i64, file_id: i64) -> AppResult<()> {
    invalidate_count_cache();
    let txn = state.public_db.begin().await?;
    lock_record(&txn, file_id).await?;
    let record = get_record(&txn, file_id).await?;
    let session = get_session(&txn, file_id).await?;
    if record.uploader_id != uploader_id {
        return Err(AppError::Forbidden("只能取消本人上传".into()));
    }
    if record.status != "uploading" && record.status != "failed" {
        return Err(AppError::Validation("该文件不在可取消状态".into()));
    }
    best_effort_cleanup(state, &record, &session).await;
    let file_update = txn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE public.files SET status='failed' WHERE id=$1 AND status IN ('uploading','failed')",
        vec![file_id.into()],
    ))
    .await?;
    if file_update.rows_affected() != 1 {
        return Err(AppError::Validation("文件状态已变化，请刷新后重试".into()));
    }
    txn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE public.file_upload_sessions SET status='aborted' WHERE file_id=$1 AND status='active'",
        vec![file_id.into()],
    ))
    .await?;
    txn.commit().await?;
    Ok(())
}

pub async fn download(
    state: &AppState,
    file_id: i64,
    inline: bool,
) -> AppResult<(FileView, SignedUpload)> {
    let record = get_record(&state.public_db, file_id).await?;
    if record.status != "completed" {
        return Err(AppError::Validation("文件尚未上传完成".into()));
    }
    let provider = provider_for_record(state, &record).await?;
    let upload = if inline {
        provider.presign_get(&record.object_key, &record.mime)?
    } else {
        provider.presign_download(&record.object_key, &record.mime, &record.name)?
    };
    Ok((record.view(), upload))
}

pub async fn rename(
    state: &AppState,
    file_id: i64,
    request: RenameFileRequest,
) -> AppResult<FileView> {
    request.validate_request()?;
    let record = get_record(&state.public_db, file_id).await?;
    if record.status != "completed" {
        return Err(AppError::Validation("只能重命名已完成文件".into()));
    }
    let updated = state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE public.files SET name=$2 WHERE id=$1 AND status='completed'",
            vec![file_id.into(), request.name.trim().into()],
        ))
        .await?;
    if updated.rows_affected() != 1 {
        return Err(AppError::Validation("文件状态已变化，请刷新后重试".into()));
    }
    Ok(get_record(&state.public_db, file_id).await?.view())
}

pub async fn delete(state: &AppState, file_id: i64) -> AppResult<()> {
    invalidate_count_cache();
    let txn = state.public_db.begin().await?;
    lock_record(&txn, file_id).await?;
    let record = get_record(&txn, file_id).await?;
    let session = get_session(&txn, file_id).await?;
    best_effort_cleanup(state, &record, &session).await;
    let now = chrono::Utc::now().naive_utc();
    let updated = txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "UPDATE public.files SET status='deleted',deleted_at=$2 WHERE id=$1 AND status <> 'deleted'", vec![file_id.into(), now.into()])).await?;
    if updated.rows_affected() != 1 {
        return Err(AppError::Validation("文件状态已变化，请刷新后重试".into()));
    }
    txn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE public.file_upload_sessions SET status='aborted' WHERE file_id=$1 AND status='active'",
        vec![file_id.into()],
    ))
    .await?;
    txn.commit().await?;
    Ok(())
}

/// 物理回收软删除超过 `retention_days` 天的文件记录。
/// 删除时对象存储里的对象已经清理，这里只清数据库行：软删除行虽然列表查不到，
/// 但会一直占用表空间、拖慢全表扫描和 COUNT。
pub async fn purge_deleted(state: &AppState, retention_days: i64) -> AppResult<u64> {
    let cutoff = chrono::Utc::now().naive_utc() - chrono::Duration::days(retention_days.max(0));
    let removed = state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "DELETE FROM public.files WHERE status='deleted' AND deleted_at IS NOT NULL AND deleted_at < $1",
            vec![cutoff.into()],
        ))
        .await?
        .rows_affected();
    if removed > 0 {
        invalidate_count_cache();
    }
    Ok(removed)
}

pub async fn list(
    state: &AppState,
    query: &FileListQuery,
    page: &PageQuery,
) -> AppResult<Page<FileView>> {
    let mut clauses = vec!["status <> 'deleted'".to_string()];
    let mut values: Vec<sea_orm::Value> = Vec::new();
    if let Some(keyword) = page.keyword_trimmed() {
        values.push(format!("%{keyword}%").into());
        clauses.push(format!("name ILIKE ${}", values.len()));
    }
    if let Some(provider) = &query.provider {
        crate::shared::storage::config::ProviderKind::parse(provider)?;
        values.push(provider.clone().into());
        clauses.push(format!("provider=${}", values.len()));
    }
    if let Some(mime) = &query.mime {
        values.push(format!("{mime}%").into());
        clauses.push(format!("mime LIKE ${}", values.len()));
    }
    if let Some(status) = &query.status {
        if !matches!(status.as_str(), "uploading" | "completed" | "failed") {
            return Err(AppError::Validation("文件状态无效".into()));
        }
        values.push(status.clone().into());
        clauses.push(format!("status=${}", values.len()));
    }
    let where_sql = clauses.join(" AND ");
    // 计数键 = 生成代次 + 过滤条件（含参数值），文件增删后代次变化，缓存整体失效。
    let count_key = format!(
        "{}|{:?}|{:?}",
        COUNT_GENERATION.load(std::sync::atomic::Ordering::Relaxed),
        where_sql,
        values
    );
    let total = match cached_total(&count_key) {
        Some(total) => total,
        None => {
            let total = state
                .public_db
                .query_one_raw(Statement::from_sql_and_values(
                    DbBackend::Postgres,
                    &format!("SELECT COUNT(*) AS total FROM public.files WHERE {where_sql}"),
                    values.clone(),
                ))
                .await?
                .and_then(|row| row.try_get::<i64>("", "total").ok())
                .unwrap_or_default() as u64;
            store_total(count_key, total);
            total
        }
    };
    let size = page.page_size();
    let offset = (page.page() - 1) * size;
    values.push(size.into());
    let limit_parameter = values.len();
    values.push(offset.into());
    let rows = state.public_db.query_all_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        &format!("SELECT id,uploader_id,name,object_key,provider,bucket,endpoint,region,path_style,mime,size,sha256,etag,status,created_at,completed_at FROM public.files WHERE {where_sql} ORDER BY created_at DESC,id DESC LIMIT ${limit_parameter} OFFSET ${}", values.len()), values)).await?;
    let items = rows
        .iter()
        .map(|row| FileRecord::from_row(row).map(|record| record.view()))
        .collect::<AppResult<Vec<_>>>()?;
    Ok(Page::new(items, total))
}

pub async fn cleanup_expired(state: &AppState) -> AppResult<u64> {
    let now = chrono::Utc::now().naive_utc();
    let rows = state.public_db.query_all_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "SELECT id,uploader_id,name,object_key,provider,bucket,endpoint,region,path_style,mime,size,sha256,etag,status,created_at,completed_at FROM public.files f WHERE status='uploading' AND EXISTS (SELECT 1 FROM public.file_upload_sessions s WHERE s.file_id=f.id AND s.status='active' AND s.expires_at<$1) LIMIT 100", vec![now.into()])).await?;
    let mut cleaned = 0;
    for row in rows {
        let Ok(record) = FileRecord::from_row(&row) else {
            continue;
        };
        let outcome: AppResult<()> = async {
            let txn = state.public_db.begin().await?;
            lock_record(&txn, record.id).await?;
            let current = get_record(&txn, record.id).await?;
            let session = get_session(&txn, record.id).await?;
            if current.status != "uploading" || session.status != "active" || session.expires_at >= now {
                return Ok(());
            }
            best_effort_cleanup(state, &current, &session).await;
            let updated = txn.execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "UPDATE public.files SET status='failed' WHERE id=$1 AND status='uploading'",
                vec![current.id.into()],
            ))
            .await?;
            if updated.rows_affected() != 1 {
                return Err(AppError::Validation("上传状态已变化".into()));
            }
            txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
                "UPDATE public.file_upload_sessions SET status='expired' WHERE file_id=$1 AND status='active'", vec![current.id.into()])).await?;
            txn.commit().await?;
            cleaned += 1;
            Ok(())
        }
        .await;
        if let Err(error) = outcome {
            tracing::warn!(
                file_id = record.id,
                error = %crate::shared::errors::redact_sensitive(&error.to_string()),
                "过期上传清理失败，将在下一轮重试"
            );
        }
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_names_and_invalid_hash() {
        assert!(
            validate_file_metadata("../secret.pdf", 1, "application/pdf", &"a".repeat(64)).is_err()
        );
        assert!(validate_file_metadata("ok.pdf", 1, "application/pdf", "not-a-hash").is_err());
        assert!(
            validate_file_metadata("ok.pdf", 1, "application/x-msdownload", &"a".repeat(64))
                .is_err()
        );
    }

    #[test]
    fn upload_rate_limit_is_scoped_by_uploader() {
        let uploader = i64::MAX;
        reserve_upload(uploader).unwrap();
        for _ in 1..UPLOADS_PER_MINUTE {
            reserve_upload(uploader).unwrap();
        }
        assert!(reserve_upload(uploader).is_err());
        assert!(reserve_upload(i64::MAX - 1).is_ok());
        release_upload(uploader);
        assert!(reserve_upload(uploader).is_ok());
    }

    #[test]
    fn camel_case_part_payloads_deserialize() {
        let request: SignPartsRequest =
            serde_json::from_value(serde_json::json!({"partNumbers": [1, 2]})).unwrap();
        assert_eq!(request.part_numbers, vec![1, 2]);
        let request: CompleteUploadRequest = serde_json::from_value(
            serde_json::json!({"parts": [{"partNumber": 1, "etag": "abc"}]}),
        )
        .unwrap();
        assert_eq!(request.parts[0].part_number, 1);
    }

    fn file_record(size: i64) -> FileRecord {
        FileRecord {
            id: 9,
            uploader_id: 11,
            name: "sample.pdf".into(),
            object_key: "user/11/sample.pdf".into(),
            provider: "minio".into(),
            bucket: "private".into(),
            endpoint: "http://127.0.0.1:9000".into(),
            region: "us-east-1".into(),
            path_style: true,
            mime: "application/pdf".into(),
            size,
            sha256: "a".repeat(64),
            etag: String::new(),
            status: "uploading".into(),
            created_at: chrono::Utc::now().naive_utc(),
            completed_at: None,
        }
    }

    fn upload_session(total_parts: u32) -> SessionRecord {
        SessionRecord {
            id: 10,
            upload_id: "remote-upload".into(),
            mode: "multipart".into(),
            part_size: 10,
            total_parts: total_parts as i32,
            status: "active".into(),
            expires_at: chrono::Utc::now().naive_utc() + chrono::Duration::hours(1),
        }
    }

    #[test]
    fn completion_rejects_duplicate_or_missing_parts() {
        let parts = vec![
            CompletePart {
                part_number: 1,
                etag: "a".into(),
            },
            CompletePart {
                part_number: 1,
                etag: "b".into(),
            },
        ];
        assert!(validate_part_set(&parts, 2).is_err());
        let parts = vec![CompletePart {
            part_number: 2,
            etag: "b".into(),
        }];
        assert!(validate_part_set(&parts, 2).is_err());
    }

    #[test]
    fn completion_head_validation_checks_size_mime_and_single_etag() {
        let record = file_record(25);
        let session = upload_session(3);
        assert_eq!(expected_part_size(&record, &session, 1), 10);
        assert_eq!(expected_part_size(&record, &session, 3), 5);
        let head = ObjectHead {
            size: 25,
            etag: Some("abc".into()),
            content_type: Some("application/pdf; charset=binary".into()),
        };
        assert_eq!(
            validate_completed_head(&record, &head, Some("abc")).unwrap(),
            "abc"
        );
        assert!(validate_completed_head(&record, &head, Some("other")).is_err());
        assert!(validate_completed_head(
            &record,
            &ObjectHead {
                size: 24,
                ..head.clone()
            },
            None
        )
        .is_err());
        assert!(validate_completed_head(
            &record,
            &ObjectHead {
                content_type: Some("text/plain".into()),
                ..head
            },
            None
        )
        .is_err());
    }

    #[tokio::test]
    async fn file_lock_uses_for_update() {
        use sea_orm::{DatabaseBackend, MockDatabase};
        let db = MockDatabase::new(DatabaseBackend::Postgres)
            .append_query_results([[std::collections::BTreeMap::from([(
                "id",
                sea_orm::Value::BigInt(Some(9)),
            )])]])
            .into_connection();
        let txn = db.begin().await.unwrap();
        lock_record(&txn, 9).await.unwrap();
        txn.commit().await.unwrap();
        let sql = db
            .into_transaction_log()
            .into_iter()
            .flat_map(|transaction| {
                transaction
                    .statements()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(sql.contains("FOR UPDATE"), "{sql}");
        assert!(sql.contains("public.files"), "{sql}");
    }
}
