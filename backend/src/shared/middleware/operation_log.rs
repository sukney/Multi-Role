//! API 访问日志自动采集中间件。
//!
//! 包裹 `/api/platform`，缓冲请求/响应体后按「路径 / 方法 / 状态」分流写入
//! 登录 / 操作 / 错误 日志：
//! - 路径以 `/login` 结尾 → 登录日志（public.platform_login_logs）
//! - method ∈ {POST, PUT, DELETE} 且非登录、未标注 `#[skip_operation_log]` → 操作日志
//! - 响应 status ≥ 500 → 错误日志（统一写 public.platform_error_logs，排除注解不影响错误日志）
//!
//! 写日志在 `tokio::spawn` 中异步进行，失败仅 `tracing::warn`，绝不阻塞或影响正常响应。

use crate::platform::modules::base::audit::models::{
    platform_error_log, platform_login_log, platform_operation_log,
};
use crate::shared::auth::decode_platform_token;
use crate::shared::db::AppState;
use crate::shared::errors::{redact_sensitive, InternalErrorDetail};
use crate::shared::response::{error_response, OperationAudit};
use crate::shared::table_meta::TableMeta;
use axum::body::{to_bytes, Body, HttpBody};
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use sea_orm::{ActiveModelTrait, EntityTrait, Set};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct OperationSummary(pub String);

/// 请求 / 响应体缓冲上限（字节）：超过则不拦截，直接透传，避免破坏大文件上传/下载
const MAX_BUFFER: u64 = 64 * 1024;
/// 入库时正文截断上限（字符）
const STORE_MAX: usize = 4000;
/// 错误详情可包含完整堆栈，使用更大的独立上限。
const ERROR_STORE_MAX: usize = 40 * 1024;

/// 供中间件收集并传递给异步写日志任务的上下文（全部为 owned 值）
struct LogCtx {
    path: String,
    method: String,
    query: String,
    status: i32,
    req_body: String,
    resp_body: String,
    ip: String,
    user_agent: String,
    browser: String,
    os: String,
    duration_ms: i64,
    token: Option<String>,
    is_login: bool,
    is_write: bool,
    audit: Option<OperationAudit>,
    internal_error: Option<InternalErrorDetail>,
}

pub async fn log_middleware(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();

    // 仅采集平台业务 API；跳过预检与非目标路径
    if method == Method::OPTIONS || !should_log(&path) {
        return next.run(req).await;
    }

    let scope = crate::shared::routes::RouteScope::Platform;
    let skip_operation_log =
        crate::shared::routes::skips_operation_log(scope, &path, method.as_str());
    let is_login = path.ends_with("/platform/login");
    let is_write = is_operation_write(&method, skip_operation_log);

    let headers = req.headers().clone();
    let query = req.uri().query().unwrap_or_default().to_string();
    let ip = extract_ip(&headers);
    let user_agent = header_str(&headers, USER_AGENT);
    let token = bearer_token(&headers);
    let (browser, os) = parse_user_agent(&user_agent);

    // 上传文件（multipart / 二进制）或超大请求体：不读入内存、不记录请求正文（操作事件本身仍记录）
    let req_body_skipped =
        is_binary_content_type(&content_type(&headers)) || content_length(&headers) > MAX_BUFFER;
    // 仅当需要且值得缓冲时才读取请求体（拿 account / 入参）
    let need_req_body = (is_login || is_write) && !req_body_skipped;

    // 缓冲请求体（需要时），随后重建 request 交给下游。未知长度 body 超过上限时明确返回 413，
    // 避免 to_bytes 失败后使用空 body 导致 handler 收到被截断的请求。
    let (req, req_body) = if need_req_body {
        let (parts, body) = req.into_parts();
        match buffer_request_body(body, MAX_BUFFER as usize).await {
            Ok((body, text)) => (Request::from_parts(parts, body), text),
            Err(response) => return response,
        }
    } else {
        (req, String::new())
    };

    let start = Instant::now();
    let resp = next.run(req).await;
    let duration_ms = start.elapsed().as_millis() as i64;
    let status = resp.status().as_u16() as i32;
    let audit = resp.extensions().get::<OperationAudit>().cloned();
    let internal_error = resp.extensions().get::<InternalErrorDetail>().cloned();

    // 只有登录 / 写操作 / 5xx 才需要记录（GET 正常响应直接透传，不缓冲响应体）
    let will_log = is_login || is_write || status >= 500;
    if !will_log {
        return resp;
    }

    // 仅在响应体大小已知且不超过上限时采集正文。Axum 的 JSON 响应通常没有 Content-Length，
    // 因此优先使用 Body 的 size_hint；未知长度（如流式/chunked）直接透传，避免破坏大响应。
    let capture_resp_body = response_capture_limit(resp.headers(), resp.body()).is_some();
    let (resp, resp_body) = if capture_resp_body {
        let (parts, body) = resp.into_parts();
        match to_bytes(body, MAX_BUFFER as usize + 1).await {
            Ok(bytes) if bytes.len() <= MAX_BUFFER as usize => {
                let text = String::from_utf8_lossy(&bytes).to_string();
                (Response::from_parts(parts, Body::from(bytes)), text)
            }
            _ => return error_response(StatusCode::BAD_GATEWAY, 502, "响应体读取失败，请稍后重试"),
        }
    } else {
        (resp, String::new())
    };

    let ctx = LogCtx {
        path,
        method: method.as_str().to_string(),
        query,
        status,
        req_body,
        resp_body,
        ip,
        user_agent,
        browser,
        os,
        duration_ms,
        token,
        is_login,
        is_write,
        audit,
        internal_error,
    };

    // 异步写日志，绝不阻塞响应；并发满时丢弃低价值日志，避免任务无限堆积。
    let permit = match state.log_semaphore.clone().try_acquire_owned() {
        Ok(permit) => permit,
        Err(_) => {
            tracing::warn!("audit log concurrency limit reached; dropping log event");
            return resp;
        }
    };
    let state = state.clone();
    tokio::spawn(async move {
        let _permit = permit;
        if let Err(e) = record(state, ctx).await {
            tracing::warn!("api log record failed: {e}");
        }
    });

    resp
}

/// 限长缓冲请求体；超限时返回 413，绝不把不完整 body 传给下游。
async fn buffer_request_body(body: Body, limit: usize) -> Result<(Body, String), Response> {
    match to_bytes(body, limit + 1).await {
        Ok(bytes) if bytes.len() <= limit => {
            let text = String::from_utf8_lossy(&bytes).to_string();
            Ok((Body::from(bytes), text))
        }
        Ok(_) => Err(error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            413,
            "请求体超过允许的大小",
        )),
        Err(error) => {
            tracing::warn!(%error, "failed to buffer request body for audit log");
            Err(error_response(
                StatusCode::BAD_REQUEST,
                400,
                "请求体读取失败",
            ))
        }
    }
}

/// 是否属于需要采集的业务路径
fn should_log(path: &str) -> bool {
    path.starts_with("/api/platform")
}

fn is_operation_write(method: &Method, skip_operation_log: bool) -> bool {
    !skip_operation_log && matches!(method.as_str(), "POST" | "PUT" | "DELETE")
}

async fn record(state: AppState, c: LogCtx) -> anyhow::Result<()> {
    let auth_cfg = state.config.auth.clone();
    let now = chrono::Utc::now().naive_utc();
    let today = now.date();

    let account: String = if c.is_login {
        json_str_field(&c.req_body, "account").unwrap_or_default()
    } else {
        c.token
            .as_deref()
            .and_then(|t| decode_platform_token(t, &auth_cfg).ok())
            .map(|cl| cl.sub)
            .unwrap_or_default()
    };

    // 1) 登录日志
    if c.is_login {
        let status = if c.status == 200 { "success" } else { "failed" };
        let message = if c.status == 200 {
            String::new()
        } else {
            extract_message(&c.resp_body)
        };
        ensure_partition::<platform_login_log::Entity>(
            &state.public_db,
            "public",
            "platform_login_logs",
            &today,
        )
        .await;
        let am = platform_login_log::ActiveModel {
            id: Set(crate::shared::idgen::next_id()),
            account: Set(truncate(&account, 100)),
            status: Set(status.to_string()),
            message: Set(truncate(&message, 500)),
            ip: Set(truncate(&c.ip, 100)),
            user_agent: Set(truncate(&c.user_agent, STORE_MAX)),
            browser: Set(truncate(&c.browser, 100)),
            os: Set(truncate(&c.os, 100)),
            duration_ms: Set(c.duration_ms),
            created_at: Set(now),
        };
        am.insert(&state.public_db).await?;
    }
    // 2) 操作日志（写方法且非登录）
    else if c.is_write {
        let req_body = truncate(&c.req_body, STORE_MAX);
        let resp_body = truncate(&c.resp_body, STORE_MAX);
        ensure_partition::<platform_operation_log::Entity>(
            &state.public_db,
            "public",
            "platform_operation_logs",
            &today,
        )
        .await;
        let description = crate::platform::routes::operation_description(&c.method, &c.path);
        let summary =
            build_operation_summary(&c.method, &c.path, &c.req_body, c.status, c.audit.as_ref());
        let am = platform_operation_log::ActiveModel {
            id: Set(crate::shared::idgen::next_id()),
            account: Set(truncate(&account, 100)),
            method: Set(truncate(&c.method, 10)),
            path: Set(truncate(&c.path, 255)),
            query: Set(truncate(&c.query, STORE_MAX)),
            request_body: Set(req_body),
            response_status: Set(c.status),
            response_body: Set(resp_body),
            duration_ms: Set(c.duration_ms),
            ip: Set(truncate(&c.ip, 100)),
            user_agent: Set(truncate(&c.user_agent, STORE_MAX)),
            browser: Set(truncate(&c.browser, 100)),
            os: Set(truncate(&c.os, 100)),
            description: Set(truncate(&description, 500)),
            summary: Set(truncate(&summary, STORE_MAX)),
            created_at: Set(now),
        };
        am.insert(&state.public_db).await?;
    }

    // 3) 错误日志（任意方法，status >= 500）
    if c.status >= 500 {
        ensure_partition::<platform_error_log::Entity>(
            &state.public_db,
            "public",
            "platform_error_logs",
            &today,
        )
        .await;
        let message = c
            .internal_error
            .as_ref()
            .map(|error| error.summary.clone())
            .unwrap_or_else(|| extract_message(&redact_sensitive(&c.resp_body)));
        let detail = build_error_detail(c.internal_error.as_ref(), &c.resp_body);
        let am = platform_error_log::ActiveModel {
            id: Set(crate::shared::idgen::next_id()),
            level: Set("error".to_string()),
            method: Set(truncate(&c.method, 10)),
            path: Set(truncate(&c.path, 255)),
            status: Set(c.status),
            message: Set(truncate(&message, 500)),
            detail: Set(truncate(&detail, ERROR_STORE_MAX)),
            ip: Set(truncate(&c.ip, 100)),
            created_at: Set(now),
        };
        am.insert(&state.public_db).await?;
    }

    Ok(())
}

/// 写入前确保当天分区存在（失败仅告警，不阻断日志写入）
async fn ensure_partition<E>(
    conn: &impl sea_orm::ConnectionTrait,
    schema: &str,
    table: &str,
    date: &chrono::NaiveDate,
) where
    E: EntityTrait,
    E::Model: TableMeta,
{
    let Some(metadata) = E::Model::PARTITION else {
        return;
    };
    let now = date.and_hms_opt(0, 0, 0).expect("零点合法");
    if let Err(e) =
        crate::shared::table_schema::ensure_current_partition(conn, schema, table, metadata, now)
            .await
    {
        tracing::warn!("ensure {schema}.{table} partition failed: {e}");
    }
}

// ============================================================================
// 头部 / UA / JSON 解析辅助
// ============================================================================

fn header_str(headers: &HeaderMap, name: axum::http::HeaderName) -> String {
    header_str_opt(headers, name.as_str()).unwrap_or_default()
}

fn header_str_opt(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v: &HeaderValue| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn content_length(headers: &HeaderMap) -> u64 {
    headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

/// 返回可安全采集的响应体大小；未知或超限时返回 None。
fn response_capture_limit(headers: &HeaderMap, body: &Body) -> Option<u64> {
    if is_binary_content_type(&content_type(headers)) {
        return None;
    }

    let header_len = content_length(headers);
    if header_len > 0 {
        return (header_len <= MAX_BUFFER).then_some(header_len);
    }

    let hint = body.size_hint();
    let upper = hint.upper()?;
    (hint.lower() > 0 && upper <= MAX_BUFFER).then_some(upper)
}

/// Content-Type 头（缺省空串）
fn content_type(headers: &HeaderMap) -> String {
    header_str(headers, CONTENT_TYPE)
}

/// 内容类型是否属于二进制 / 文件（上传下载这类不记录正文）
fn is_binary_content_type(ct: &str) -> bool {
    let main = ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if main.is_empty() {
        return false;
    }
    // multipart 表单（文件上传）一律视为二进制，不读取正文
    if main.starts_with("multipart/") {
        return true;
    }
    const BINARY_PREFIXES: &[&str] = &[
        "image/",
        "audio/",
        "video/",
        "font/",
        "model/",
        "application/octet-stream",
        "application/pdf",
        "application/zip",
        "application/gzip",
        "application/x-tar",
        "application/x-7z-compressed",
        "application/x-rar-compressed",
        "application/x-msdownload",
        "application/x-protobuf",
        "application/grpc",
    ];
    BINARY_PREFIXES.iter().any(|p| main.starts_with(p))
}

/// 从 x-forwarded-for（首个）→ x-real-ip 提取客户端 IP
fn extract_ip(headers: &HeaderMap) -> String {
    if let Some(xff) = header_str_opt(headers, "x-forwarded-for") {
        if let Some(first) = xff.split(',').next() {
            let ip = first.trim().to_string();
            if !ip.is_empty() {
                return ip;
            }
        }
    }
    header_str_opt(headers, "x-real-ip").unwrap_or_default()
}

/// 轻量 User-Agent 解析（不引新依赖）：返回 (浏览器+版本号, 操作系统)
fn parse_user_agent(ua: &str) -> (String, String) {
    let browser = if ua.contains("Edg/") || ua.contains("Edge/") {
        with_version(
            "Edge",
            version_after(ua, "Edg/").or_else(|| version_after(ua, "Edge/")),
        )
    } else if ua.contains("OPR/") || ua.contains("Opera") {
        with_version(
            "Opera",
            version_after(ua, "OPR/").or_else(|| version_after(ua, "Opera/")),
        )
    } else if ua.contains("Chrome") || ua.contains("CriOS") {
        with_version(
            "Chrome",
            version_after(ua, "Chrome/").or_else(|| version_after(ua, "CriOS/")),
        )
    } else if ua.contains("Firefox") || ua.contains("FxiOS") {
        with_version(
            "Firefox",
            version_after(ua, "Firefox/").or_else(|| version_after(ua, "FxiOS/")),
        )
    } else if ua.contains("Safari") {
        // Safari 版本号在 "Version/" token（Safari/ 后面是 AppleWebKit 版本）
        with_version("Safari", version_after(ua, "Version/"))
    } else {
        "Unknown".to_string()
    };
    let os = if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("iPhone") || ua.contains("iPad") || ua.contains("iPod") {
        "iOS"
    } else if ua.contains("Mac OS") || ua.contains("Macintosh") {
        "macOS"
    } else if ua.contains("Linux") || ua.contains("X11") {
        "Linux"
    } else {
        "Unknown"
    };
    (browser, os.to_string())
}

/// 拼接浏览器名与版本号；无版本时仅返回名称
fn with_version(name: &str, ver: Option<String>) -> String {
    match ver {
        Some(v) => format!("{name} {v}"),
        None => name.to_string(),
    }
}

/// 提取 `token` 后紧跟的版本号（仅数字与点），遇到其他字符即结束
fn version_after(ua: &str, token: &str) -> Option<String> {
    let idx = ua.find(token)? + token.len();
    let v: String = ua[idx..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let v = v.trim_matches('.');
    if v.is_empty() {
        None
    } else {
        Some(v.to_string())
    }
}

/// 从 JSON 字符串取某字段的字符串值
fn json_str_field(s: &str, key: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(s)
        .ok()?
        .get(key)
        .and_then(|v| v.as_str())
        .map(|v| v.to_string())
}

/// 从响应体提取错误摘要（统一信封为 {code,msg,data}，msg 为友好提示；
/// 兼容旧格式 message / error 字段，最后回退纯文本）。
fn extract_message(body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
        for key in ["msg", "message", "error"] {
            if let Some(m) = v.get(key).and_then(|x| x.as_str()) {
                return m.to_string();
            }
        }
    }
    body.trim().to_string()
}

fn build_error_detail(internal_error: Option<&InternalErrorDetail>, response_body: &str) -> String {
    let response_body = redact_sensitive(response_body);
    match internal_error {
        Some(error) => format!("{}\n\n[http_response]\n{}", error.detail, response_body),
        None if response_body.is_empty() => "No response body captured".to_string(),
        None => response_body,
    }
}

/// 按字符数截断（保证 UTF-8 字符边界）
fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max).collect()
}

fn entity_column_meta(path: &str) -> &'static [crate::entities::ColumnMeta] {
    crate::shared::entity_metadata::for_path(path).map_or(&[], |metadata| metadata.columns)
}

/// 从实体 comment 提取首个短句，避免把括号中的业务说明带入日志摘要。
fn short_field_label(comment: &str) -> &str {
    comment
        .split(['（', '(', '：', ':', '，', ',', '；', ';'])
        .next()
        .unwrap_or(comment)
        .trim()
}

fn field_label(path: &str, key: &str) -> String {
    if let Some(column) = entity_column_meta(path)
        .iter()
        .find(|column| column.name == key)
    {
        if let Some(label) = column.label {
            return label.to_string();
        }
        let label = short_field_label(column.comment);
        if !label.is_empty() {
            return label.to_string();
        }
    }

    // 仅保留虚拟字段和非实体资源的兜底；实体字段以 COLUMN_META 为准。
    match key {
        "username" => "用户名",
        "role_ids" => "角色",
        "enabled" => "启用状态",
        "name" => "名称",
        "code" => "编码",
        "description" => "描述",
        "password" => "密码",
        "ids" if path.contains("/menus") => "菜单",
        "ids" => "角色",
        _ => key,
    }
    .to_string()
}

fn build_operation_summary(
    method: &str,
    path: &str,
    req_body: &str,
    status: i32,
    audit: Option<&OperationAudit>,
) -> String {
    // DELETE 通常没有请求体，必须先根据路径和删除前快照生成摘要。
    if method.eq_ignore_ascii_case("DELETE") {
        return build_delete_summary(path, status, audit);
    }

    let request: serde_json::Value =
        serde_json::from_str(req_body).unwrap_or(serde_json::Value::Null);
    let object = match request {
        serde_json::Value::Object(ref value) => value,
        _ => return String::new(),
    };

    let subject = path
        .split('/')
        .position(|segment| segment == "users")
        .and_then(|index| path.split('/').nth(index + 1))
        .filter(|id| *id != "roles" && *id != "password")
        .map(|id| {
            let resource = crate::shared::entity_metadata::for_path(path)
                .map(|metadata| metadata.label)
                .filter(|label| !label.is_empty())
                .unwrap_or("用户");
            format!("{resource} {id}")
        })
        .unwrap_or_default();

    // 先保持请求字段顺序，再补上服务端因省略字段而实际写入的默认值。
    let mut keys = object.keys().cloned().collect::<Vec<_>>();
    if method == "PUT" {
        if let Some(snapshot) = audit {
            for key in snapshot.before.keys().chain(snapshot.after.keys()) {
                if !is_system_field(key) && changed_field(audit, key) && !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
        }
    }

    let fields: Vec<String> = keys
        .iter()
        .filter(|key| !is_sensitive_field(key) || safe_password_field(audit, key))
        .filter(|key| method != "PUT" || changed_field(audit, key))
        .map(|key| {
            let label = field_label(path, key);
            let new_value = audit
                .and_then(|snapshot| snapshot.after.get(key))
                .or_else(|| object.get(key))
                .unwrap_or(&serde_json::Value::Null);
            if method == "PUT" {
                let old_value = audit
                    .and_then(|snapshot| snapshot.before.get(key))
                    .map(format_log_value)
                    .unwrap_or_else(|| "无".to_string());
                format!("{}：{} → {}", label, old_value, format_log_value(new_value))
            } else {
                format!("{}：{}", label, format_log_value(new_value))
            }
        })
        .collect();

    if fields.is_empty() {
        return String::new();
    }

    match method {
        "POST" => format!(
            "{}新增{}",
            if subject.is_empty() {
                String::new()
            } else {
                format!("{}：", subject)
            },
            fields.join("，")
        ),
        "PUT" => format!(
            "{}修改{}",
            if subject.is_empty() {
                String::new()
            } else {
                format!("{}：", subject)
            },
            fields.join("，")
        ),
        _ => fields.join("，"),
    }
}

fn build_delete_summary(path: &str, status: i32, audit: Option<&OperationAudit>) -> String {
    let segments = path.trim_matches('/').split('/').collect::<Vec<_>>();
    let resource = crate::shared::entity_metadata::for_path(path)
        .map(|metadata| metadata.label)
        .filter(|label| !label.is_empty())
        .unwrap_or("记录");
    let id = if segments.first() == Some(&"api") {
        segments
            .get(3)
            .copied()
            .filter(|segment| !matches!(*segment, "sync-all"))
    } else {
        segments
            .last()
            .copied()
            .filter(|segment| segments.len() > 1 && !matches!(*segment, "sync-all"))
    };

    let mut summary = format!("删除{resource}");
    if let Some(id) = id {
        summary.push_str(&format!("（ID：{id}）"));
    }

    if let Some(snapshot) = audit {
        let columns = entity_column_meta(path);
        let keys = if columns.is_empty() {
            snapshot
                .before
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
        } else {
            columns
                .iter()
                .filter(|column| column.audit)
                .map(|column| column.name)
                .collect::<Vec<_>>()
        };
        let fields = keys
            .into_iter()
            .filter(|key| !is_sensitive_field(key))
            .filter_map(|key| {
                let value = snapshot.before.get(key)?;
                if value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()) {
                    return None;
                }
                let label = field_label(path, key);
                Some(format!("{label}：{}", format_log_value(value)))
            })
            .collect::<Vec<_>>();
        if !fields.is_empty() {
            summary.push_str(&format!("：{}", fields.join("；")));
        }
    }

    summary.push_str(if (200..300).contains(&status) {
        "，已删除"
    } else {
        "，删除失败"
    });
    summary
}

fn is_sensitive_field(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "password" | "old_password" | "new_password" | "password_hash" | "token" | "secret"
    )
}

fn changed_field(audit: Option<&OperationAudit>, key: &str) -> bool {
    match audit {
        Some(snapshot) => snapshot.before.get(key) != snapshot.after.get(key),
        None => true,
    }
}

fn is_system_field(key: &str) -> bool {
    matches!(key, "id" | "created_at" | "updated_at")
}

/// password 仅允许使用 handler 写入的安全占位状态，原始密码永不进入快照。
fn safe_password_field(audit: Option<&OperationAudit>, key: &str) -> bool {
    key == "password"
        && audit.is_some_and(|snapshot| {
            snapshot.before.contains_key(key) && snapshot.after.contains_key(key)
        })
}

fn format_log_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "空值".to_string(),
        serde_json::Value::Array(values) if values.is_empty() => "无".to_string(),
        serde_json::Value::Bool(v) => v.to_string(),
        serde_json::Value::Number(v) => v.to_string(),
        serde_json::Value::String(v) if v.is_empty() => "空值".to_string(),
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Array(v) => v
            .iter()
            .map(format_log_value)
            .collect::<Vec<_>>()
            .join("、"),
        serde_json::Value::Object(_) => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use serde_json::json;

    fn user_audit() -> OperationAudit {
        OperationAudit::between(
            &json!({
                "username": "alice",
                "email": "old@example.com",
                "phone": "13800000000",
                "name": "旧姓名",
                "password_hash": "old-secret"
            }),
            &json!({
                "username": "alice",
                "email": "new@example.com",
                "phone": null,
                "name": "旧姓名",
                "password_hash": "new-secret"
            }),
        )
        .with_field("role_ids", json!(["管理员"]), json!(["管理员", "审核员"]))
        .with_field("org_id", json!(null), json!(8743476655825797i64))
    }

    #[test]
    fn skip_annotation_only_disables_operation_log_for_write_methods() {
        for method in [Method::POST, Method::PUT, Method::DELETE] {
            assert!(is_operation_write(&method, false));
            assert!(!is_operation_write(&method, true));
        }
        assert!(!is_operation_write(&Method::GET, false));
    }

    #[test]
    fn entity_field_labels_come_from_column_metadata() {
        assert_eq!(field_label("/api/platform/users/123", "org_id"), "部门");
        assert_eq!(field_label("/api/platform/users/123", "username"), "用户名");
        assert_eq!(field_label("/api/platform/users/123/roles", "ids"), "角色");
        assert_eq!(field_label("/api/platform/roles/123/menus", "ids"), "菜单");
    }

    #[test]
    fn update_summary_contains_before_and_after_values() {
        let audit = user_audit();
        let summary = build_operation_summary(
            "PUT",
            "/api/platform/users/123",
            r#"{"username":"alice","email":"new@example.com","phone":null,"name":"旧姓名","role_ids":[2]}"#,
            200,
            Some(&audit),
        );

        assert!(summary.contains("邮箱地址：old@example.com → new@example.com"));
        assert!(summary.contains("手机号：13800000000 → 空值"));
        assert!(summary.contains("角色：管理员 → 管理员、审核员"));
        assert!(summary.contains("部门：空值 → 8743476655825797"));
        assert!(!summary.contains("org_id"));
        assert!(!summary.contains("姓名"));
        assert!(!summary.contains("secret"));
    }

    #[test]
    fn create_summary_keeps_new_values_and_redacts_password() {
        let summary = build_operation_summary(
            "POST",
            "/api/platform/users",
            r#"{"username":"alice","password":"plain-text"}"#,
            200,
            None,
        );

        assert_eq!(summary, "新增用户名：alice");
        assert!(!summary.contains("plain-text"));
    }

    #[test]
    fn password_reset_summary_uses_safe_status_instead_of_plaintext() {
        let audit =
            OperationAudit::default().with_safe_field("password", json!("已设置"), json!("已重置"));
        let summary = build_operation_summary(
            "PUT",
            "/api/platform/users/123/password",
            r#"{"password":"new-plain-text"}"#,
            200,
            Some(&audit),
        );

        assert_eq!(summary, "用户 123：修改密码：已设置 → 已重置");
        assert!(!summary.contains("new-plain-text"));
    }

    #[test]
    fn update_summary_includes_server_defaults_for_omitted_fields() {
        let audit = OperationAudit::between(
            &json!({
                "id": 1,
                "name": "菜单",
                "code": "menu_code",
                "path": "/old",
                "icon": "old-icon",
                "sort": 10,
                "updated_at": "2026-01-01"
            }),
            &json!({
                "id": 1,
                "name": "菜单",
                "code": "menu_code",
                "path": "",
                "icon": "",
                "sort": 0,
                "updated_at": "2026-01-02"
            }),
        );
        let summary = build_operation_summary(
            "PUT",
            "/api/platform/menus/1",
            r#"{"name":"菜单","code":"menu_code"}"#,
            200,
            Some(&audit),
        );

        assert!(summary.contains("前端路由路径：/old → 空值"));
        assert!(summary.contains("图标名称：old-icon → 空值"));
        assert!(summary.contains("排序值：10 → 0"));
        assert!(!summary.contains("updated_at"));
        assert!(!summary.contains("2026-01-02"));
    }

    #[test]
    fn delete_summary_without_body_uses_path_target() {
        let summary = build_operation_summary("DELETE", "/api/platform/users/123", "", 200, None);

        assert_eq!(summary, "删除用户（ID：123），已删除");
    }

    #[test]
    fn delete_summary_parses_unregistered_resource_id_from_standard_path() {
        let summary =
            build_operation_summary("DELETE", "/api/platform/products/123", "", 200, None);
        let bulk = build_operation_summary("DELETE", "/api/platform/products", "", 200, None);

        assert_eq!(summary, "删除记录（ID：123），已删除");
        assert_eq!(bulk, "删除记录，已删除");
    }

    #[test]
    fn delete_summary_uses_before_snapshot_and_redacts_password() {
        let audit = OperationAudit::deleted(&json!({
            "id": 123,
            "username": "alice",
            "email": "alice@example.com",
            "phone": "13800000000",
            "name": "Alice",
            "password_hash": "plain-text"
        }));
        let summary =
            build_operation_summary("DELETE", "/api/platform/users/123", "", 200, Some(&audit));

        assert_eq!(
            summary,
            "删除用户（ID：123）：邮箱地址：alice@example.com；用户名：alice；手机号：13800000000；用户姓名：Alice，已删除"
        );
        assert!(!summary.contains("plain-text"));
    }

    #[test]
    fn delete_summary_identifies_roles_and_menus() {
        let role = OperationAudit::deleted(&json!({"name": "审核员", "code": "auditor"}));
        let menu = OperationAudit::deleted(
            &json!({"name": "用户管理", "code": "users", "path": "/users"}),
        );

        assert_eq!(
            build_operation_summary("DELETE", "/api/platform/roles/1", "", 200, Some(&role)),
            "删除角色（ID：1）：角色名称：审核员；角色编码：auditor，已删除"
        );
        assert_eq!(
            build_operation_summary("DELETE", "/api/platform/menus/2", "", 200, Some(&menu)),
            "删除菜单（ID：2）：菜单名称：用户管理；菜单编码：users；前端路由路径：/users，已删除"
        );
    }

    #[test]
    fn failed_delete_summary_does_not_claim_success() {
        let summary = build_operation_summary("DELETE", "/api/platform/users/123", "", 404, None);

        assert_eq!(summary, "删除用户（ID：123），删除失败");
    }

    #[test]
    fn error_detail_prefers_internal_exception_and_keeps_response() {
        let internal = InternalErrorDetail {
            summary: "Database error: relation missing".to_string(),
            detail: "[internal_error]\nmessage: relation missing\n[backtrace]\nframe".to_string(),
        };
        let detail = build_error_detail(
            Some(&internal),
            r#"{"code":500,"msg":"服务器内部错误，请稍后重试","data":null}"#,
        );

        assert!(detail.contains("relation missing"));
        assert!(detail.contains("[backtrace]"));
        assert!(detail.contains("[http_response]"));
        assert!(detail.contains("服务器内部错误"));
    }

    #[test]
    fn legacy_error_detail_keeps_response_and_redacts_secrets() {
        let detail = build_error_detail(None, "token=legacy-secret");
        assert_eq!(detail, "token=[REDACTED]");
        assert!(!detail.contains("legacy-secret"));
    }

    #[test]
    fn audit_snapshot_redacts_sensitive_fields() {
        let audit = user_audit();
        assert!(!audit.before.contains_key("password_hash"));
        assert!(!audit.after.contains_key("password_hash"));
    }

    #[test]
    fn json_response_without_content_length_is_captured() {
        let response = axum::Json(json!({"code": 0, "msg": "ok", "data": null})).into_response();

        assert_eq!(content_length(response.headers()), 0);
        assert!(response_capture_limit(response.headers(), response.body()).is_some());
    }

    #[test]
    fn oversized_response_without_content_length_is_not_captured() {
        let headers = HeaderMap::new();
        let body = Body::from("x".repeat(MAX_BUFFER as usize + 1));

        assert_eq!(response_capture_limit(&headers, &body), None);
    }

    #[test]
    fn binary_response_is_not_captured() {
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        let body = Body::from("binary");

        assert!(is_binary_content_type(&content_type(&headers)));
        assert_eq!(response_capture_limit(&headers, &body), None);
    }

    #[tokio::test]
    async fn request_body_buffer_preserves_body_within_limit() {
        let (body, text) = buffer_request_body(Body::from("payload"), 64)
            .await
            .expect("small body should be buffered");

        assert_eq!(text, "payload");
        assert_eq!(to_bytes(body, 128).await.unwrap(), "payload");
    }

    #[tokio::test]
    async fn request_body_buffer_rejects_unknown_length_body_over_limit() {
        let response = buffer_request_body(Body::from("x".repeat(65)), 64)
            .await
            .expect_err("oversized body must not be passed downstream");

        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
