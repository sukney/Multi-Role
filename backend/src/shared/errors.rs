use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use std::backtrace::Backtrace;
use thiserror::Error;

use crate::shared::response::error_response;

/// 内部异常及其产生位置。堆栈在错误转换时捕获，而不是等到 HTTP 响应生成时再捕获。
#[derive(Debug)]
pub struct InternalError {
    message: String,
    backtrace: Backtrace,
}

impl InternalError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            backtrace: Backtrace::force_capture(),
        }
    }
}

impl std::fmt::Display for InternalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// 数据库异常及其产生位置。
#[derive(Debug)]
pub struct DatabaseError {
    error: sea_orm::DbErr,
    backtrace: Backtrace,
}

impl DatabaseError {
    fn new(error: sea_orm::DbErr) -> Self {
        Self {
            error,
            backtrace: Backtrace::force_capture(),
        }
    }
}

impl std::fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.error)
    }
}

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Missing or invalid JWT token")]
    Unauthorized,

    #[error("Invalid email or password")]
    InvalidCredentials,

    #[error("Account locked: {0}")]
    AccountLocked(String),

    #[error("Database error: {0}")]
    Database(DatabaseError),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("Internal server error: {0}")]
    Internal(InternalError),
}

impl AppError {
    /// 创建内部异常，并在当前调用点捕获堆栈。
    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(InternalError::new(message))
    }

    /// 将并发唯一约束竞争转换为可重试的业务校验错误。
    pub fn unique_conflict(error: sea_orm::DbErr, message: impl Into<String>) -> Self {
        if sql_state(&error).as_deref() == Some("23505") {
            Self::Validation(message.into())
        } else {
            Self::from(error)
        }
    }

    /// 将外键约束竞争转换为业务校验错误。
    pub fn relation_conflict(error: sea_orm::DbErr, message: impl Into<String>) -> Self {
        if sql_state(&error).as_deref() == Some("23503") {
            Self::Validation(message.into())
        } else {
            Self::from(error)
        }
    }

    /// 写入同时可能触发唯一索引或外键，按 SQLSTATE 分别给出业务提示。
    pub fn write_conflict(
        error: sea_orm::DbErr,
        unique_message: impl Into<String>,
        relation_message: impl Into<String>,
    ) -> Self {
        match sql_state(&error).as_deref() {
            Some("23505") => Self::Validation(unique_message.into()),
            Some("23503") => Self::Validation(relation_message.into()),
            _ => Self::from(error),
        }
    }

    fn error_type(&self) -> &'static str {
        match self {
            Self::Database(_) => "Database",
            Self::Internal(_) => "Internal",
            _ => "App",
        }
    }

    fn backtrace(&self) -> Option<&Backtrace> {
        match self {
            Self::Database(error) => Some(&error.backtrace),
            Self::Internal(error) => Some(&error.backtrace),
            _ => None,
        }
    }
}

pub(crate) fn sql_state(error: &sea_orm::DbErr) -> Option<String> {
    use sea_orm::DbErr;
    let runtime = match error {
        DbErr::Conn(error) | DbErr::Exec(error) | DbErr::Query(error) => Some(error),
        _ => None,
    };
    match runtime? {
        sea_orm::RuntimeErr::SqlxError(error) => error
            .as_database_error()
            .and_then(|error| error.code())
            .map(|code| code.into_owned()),
        _ => None,
    }
}

impl From<sea_orm::DbErr> for AppError {
    fn from(error: sea_orm::DbErr) -> Self {
        Self::Database(DatabaseError::new(error))
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        Self::Database(DatabaseError::new(sea_orm::DbErr::Custom(err.to_string())))
    }
}

impl From<anyhow::Error> for AppError {
    fn from(err: anyhow::Error) -> Self {
        // `{:#}` 会保留 anyhow 的错误链，避免只留下最外层一句提示。
        Self::internal(format!("{err:#}"))
    }
}

/// 仅通过 Response extensions 在服务端中间件之间传递，不会序列化到 HTTP 响应体。
#[derive(Clone, Debug)]
pub(crate) struct InternalErrorDetail {
    pub(crate) summary: String,
    pub(crate) detail: String,
}

impl InternalErrorDetail {
    const MAX_DETAIL_CHARS: usize = 32 * 1024;

    pub(crate) fn capture(
        error_type: &str,
        message: impl Into<String>,
        backtrace: Option<&Backtrace>,
    ) -> Self {
        let message = redact_sensitive(&message.into());
        let summary = truncate_chars(message.lines().next().unwrap_or("服务器内部错误"), 500);
        let backtrace = backtrace
            .map(|trace| redact_sensitive(&trace.to_string()))
            .unwrap_or_else(|| "unavailable".to_string());
        let detail = format!(
            "[internal_error]\ntype: {error_type}\nmessage: {message}\n\n[backtrace]\n{backtrace}"
        );
        Self {
            summary,
            detail: truncate_with_notice(&detail, Self::MAX_DETAIL_CHARS),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // (语义 HTTP 状态, 业务 code, 回传前端的友好中文提示)
        // 真实错误细节只写日志，不外泄给前端。
        let (status, msg) = match &self {
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "未授权或登录已失效，请重新登录".to_string(),
            ),
            AppError::InvalidCredentials => {
                (StatusCode::UNAUTHORIZED, "账号或密码错误".to_string())
            }
            AppError::AccountLocked(msg) => (StatusCode::LOCKED, msg.clone()),
            AppError::Validation(msg) => (StatusCode::BAD_REQUEST, msg.clone()),
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, msg.clone()),
            AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, msg.clone()),
            AppError::Database(_) | AppError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "服务器内部错误，请稍后重试".to_string(),
            ),
        };

        let internal_detail = status.is_server_error().then(|| {
            InternalErrorDetail::capture(self.error_type(), self.to_string(), self.backtrace())
        });

        // 5xx 记 error 日志（含真实细节）；4xx 记 warn。
        if status.is_server_error() {
            tracing::error!(
                error = internal_detail
                    .as_ref()
                    .map(|detail| detail.summary.as_str())
                    .unwrap_or_default(),
                "Request error"
            );
        } else {
            tracing::warn!(error = %self, "Request error");
        }

        let mut response = error_response(status, status.as_u16() as i32, msg);
        if let Some(detail) = internal_detail {
            response.extensions_mut().insert(detail);
        }
        response
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn truncate_with_notice(value: &str, max: usize) -> String {
    const NOTICE: &str = "\n… [detail truncated]";
    if value.chars().count() <= max {
        return value.to_string();
    }
    let keep = max.saturating_sub(NOTICE.chars().count());
    format!("{}{NOTICE}", truncate_chars(value, keep))
}

/// 错误文本脱敏。仅处理异常文本和堆栈，不记录请求体、请求头或 Cookie。
pub(crate) fn redact_sensitive(value: &str) -> String {
    let value = redact_private_keys(value);
    let value = redact_password_hashes(&value);
    let value = redact_urls(&value);
    let value = redact_assignments(&value);
    redact_tokens(&value)
}

fn redact_password_hashes(value: &str) -> String {
    const PREFIXES: &[&str] = &["$argon2", "$2a$", "$2b$", "$2y$", "$scrypt$", "$pbkdf2$"];
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    while let Some((start, prefix_len)) = PREFIXES
        .iter()
        .filter_map(|prefix| {
            value[cursor..]
                .find(prefix)
                .map(|start| (cursor + start, prefix.len()))
        })
        .min_by_key(|(start, _)| *start)
    {
        let mut end = start + prefix_len;
        while end < value.len()
            && !value.as_bytes()[end].is_ascii_whitespace()
            && !matches!(
                value.as_bytes()[end],
                b'"' | b'\'' | b'<' | b'>' | b'}' | b']' | b')'
            )
        {
            end += 1;
        }
        output.push_str(&value[cursor..start]);
        output.push_str("[REDACTED]");
        cursor = end;
    }
    output.push_str(&value[cursor..]);
    output
}

fn redact_private_keys(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    while let Some(relative) = value[cursor..].find("-----BEGIN ") {
        let begin = cursor + relative;
        let Some(header_end) = value[begin + 11..]
            .find("-----")
            .map(|end| begin + 11 + end + 5)
        else {
            break;
        };
        let header = &value[begin..header_end];
        let Some(label) = header
            .strip_prefix("-----BEGIN ")
            .and_then(|text| text.strip_suffix("-----"))
        else {
            break;
        };
        let end_marker = format!("-----END {label}-----");
        let Some(end) = value[header_end..]
            .find(&end_marker)
            .map(|end| header_end + end + end_marker.len())
        else {
            // 不完整私钥同样按敏感内容处理，避免剩余正文泄漏。
            output.push_str(&value[cursor..begin]);
            output.push_str("[REDACTED PRIVATE KEY]");
            cursor = value.len();
            break;
        };
        output.push_str(&value[cursor..begin]);
        output.push_str("[REDACTED PRIVATE KEY]");
        cursor = end;
    }
    output.push_str(&value[cursor..]);
    output
}

fn redact_urls(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    let mut search_from = 0;
    while let Some(relative) = value[search_from..].find("://") {
        let scheme_end = search_from + relative;
        let mut scheme_start = scheme_end;
        while scheme_start > 0 {
            let ch = value.as_bytes()[scheme_start - 1];
            if !ch.is_ascii_alphanumeric() && !matches!(ch, b'+' | b'-' | b'.') {
                break;
            }
            scheme_start -= 1;
        }
        let scheme = value[scheme_start..scheme_end].to_ascii_lowercase();
        if !matches!(
            scheme.as_str(),
            "postgres" | "postgresql" | "mysql" | "redis" | "http" | "https"
        ) {
            search_from = scheme_end + 3;
            continue;
        }

        let token_start = scheme_end + 3;
        let token_len = value[token_start..]
            .find(|ch: char| {
                ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ']' | '}')
            })
            .unwrap_or(value.len() - token_start);
        let token_end = token_start + token_len;
        output.push_str(&value[cursor..scheme_start]);
        output.push_str(&redact_url_credentials(
            &scheme,
            &value[token_start..token_end],
        ));
        cursor = token_end;
        search_from = token_end;
    }
    output.push_str(&value[cursor..]);
    output
}

fn redact_url_credentials(scheme: &str, token: &str) -> String {
    let authority_end = token.find(['/', '?', '#']).unwrap_or(token.len());
    let authority = &token[..authority_end];
    let Some(at) = authority.rfind('@') else {
        return token.to_string();
    };
    let user_info = &authority[..at];
    let Some(colon) = user_info.find(':') else {
        return token.to_string();
    };
    format!(
        "{scheme}://{}:[REDACTED]@{}{}",
        &user_info[..colon],
        &authority[at + 1..],
        &token[authority_end..]
    )
}

fn redact_assignments(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    let mut index = 0;
    while index < bytes.len() {
        if !is_ident_start(bytes[index]) || (index > 0 && is_ident_continue(bytes[index - 1])) {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && is_ident_continue(bytes[index]) {
            index += 1;
        }
        let key = value[start..index].to_ascii_lowercase().replace('-', "_");
        if !is_sensitive_key(&key) {
            continue;
        }

        let mut value_start = index;
        // JSON 的键末尾还有一个引号，例如 "access_token": "..."。
        if value_start < bytes.len() && matches!(bytes[value_start], b'"' | b'\'') {
            value_start += 1;
        }
        while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        if value_start >= bytes.len() || !matches!(bytes[value_start], b':' | b'=') {
            continue;
        }
        value_start += 1;
        while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        if value_start >= bytes.len() {
            continue;
        }

        let quote = matches!(bytes[value_start], b'"' | b'\'').then(|| bytes[value_start]);
        let content_start = value_start + usize::from(quote.is_some());
        let mut value_end = content_start;
        if let Some(quote) = quote {
            while value_end < bytes.len() {
                if bytes[value_end] == b'\\' {
                    value_end = (value_end + 2).min(bytes.len());
                    continue;
                }
                if bytes[value_end] == quote {
                    break;
                }
                value_end += 1;
            }
        } else {
            while value_end < bytes.len()
                && !bytes[value_end].is_ascii_whitespace()
                && !matches!(bytes[value_end], b',' | b';' | b'&' | b'}' | b']' | b')')
            {
                value_end += 1;
            }
            if key == "authorization" {
                let scheme = &value[value_start..value_end];
                if scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("basic") {
                    while value_end < bytes.len() && bytes[value_end].is_ascii_whitespace() {
                        value_end += 1;
                    }
                    while value_end < bytes.len()
                        && !bytes[value_end].is_ascii_whitespace()
                        && !matches!(bytes[value_end], b',' | b';' | b'&' | b'}' | b']' | b')')
                    {
                        value_end += 1;
                    }
                }
            }
        }
        if value_end == content_start {
            continue;
        }

        output.push_str(&value[cursor..content_start]);
        output.push_str("[REDACTED]");
        if let Some(quote) = quote {
            output.push(quote as char);
            if value_end < bytes.len() && bytes[value_end] == quote {
                value_end += 1;
            }
        }
        cursor = value_end;
        index = value_end;
    }
    output.push_str(&value[cursor..]);
    output
}

fn is_ident_start(ch: u8) -> bool {
    ch.is_ascii_alphabetic() || ch == b'_'
}

fn is_ident_continue(ch: u8) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'-')
}

fn is_sensitive_key(key: &str) -> bool {
    key.contains("password")
        || matches!(
            key,
            "passwd" | "pwd" | "authorization" | "cookie" | "set_cookie"
        )
        || key.contains("secret")
        || key.contains("token")
        || key.contains("credential")
        || key.contains("api_key")
        || key.contains("apikey")
        || key.contains("access_key")
        || key.contains("private_key")
        || key.contains("session_key")
        || matches!(key, "jwt" | "dsn" | "database_url")
}

fn redact_tokens(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_alphanumeric()
            && !matches!(bytes[index], b'_' | b'-' | b'.' | b'$' | b'/' | b'+' | b'=')
        {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric()
                || matches!(bytes[index], b'_' | b'-' | b'.' | b'$' | b'/' | b'+' | b'='))
        {
            index += 1;
        }
        let mut end = index;
        while end > start && bytes[end - 1] == b'.' {
            end -= 1;
        }
        let token = &value[start..end];
        if looks_like_secret_token(token) {
            output.push_str(&value[cursor..start]);
            output.push_str("[REDACTED]");
            output.push_str(&value[end..index]);
            cursor = index;
        }
    }
    output.push_str(&value[cursor..]);
    output
}

fn looks_like_secret_token(token: &str) -> bool {
    if token.len() >= 12
        && matches!(
            token,
            prefix if prefix.starts_with("sk-")
                || prefix.starts_with("ghp_")
                || prefix.starts_with("github_pat_")
                || prefix.starts_with("AKIA")
                || prefix.starts_with("ASIA")
                || prefix.starts_with("xoxb-")
                || prefix.starts_with("xoxp-")
        )
    {
        return true;
    }
    if token.len() >= 12
        && ["$argon2", "$2a$", "$2b$", "$2y$", "$scrypt$", "$pbkdf2$"]
            .iter()
            .any(|prefix| token.starts_with(prefix))
    {
        return true;
    }
    let parts = token.split('.').collect::<Vec<_>>();
    parts.len() == 3
        && parts.iter().all(|part| {
            part.len() >= 4
                && part
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'-' | b'='))
        })
}

/// 按 PostgreSQL varchar(n) 的字符语义校验文本长度。
pub fn validate_max_length(field: &str, value: &str, max: usize) -> AppResult<()> {
    if value.chars().count() > max {
        return Err(AppError::Validation(format!(
            "{field}不能超过 {max} 个字符"
        )));
    }
    Ok(())
}

/// 校验登录密码长度；更新接口允许空值表示不修改密码。
pub fn validate_password_length(password: &str, allow_empty: bool) -> AppResult<()> {
    if allow_empty && password.is_empty() {
        return Ok(());
    }
    let length = password.chars().count();
    if length < 6 {
        return Err(AppError::Validation("密码至少 6 位".to_string()));
    }
    validate_max_length("密码", password, 255)
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[test]
    fn malformed_sensitive_values_are_redacted_without_panicking() {
        let redacted = redact_sensitive("password=\"unterminated-secret");
        assert!(!redacted.contains("unterminated-secret"));

        let redacted = redact_sensitive("-----BEGIN PRIVATE KEY-----\nprivate-body");
        assert!(!redacted.contains("private-body"));
        assert!(redacted.contains("[REDACTED PRIVATE KEY]"));
    }

    #[test]
    fn assignment_redaction_handles_json_and_authorization() {
        assert_eq!(
            redact_assignments(r#"{"access_token":"json-token","client_secret":"client-secret"}"#),
            r#"{"access_token":"[REDACTED]","client_secret":"[REDACTED]"}"#
        );
        assert_eq!(
            redact_assignments("Authorization: Bearer header-token"),
            "Authorization: [REDACTED]"
        );
    }

    #[test]
    fn redacts_common_secret_formats() {
        let value = concat!(
            "postgres://app:url-pass@localhost:5432/app?token=query-token ",
            "password = \"plain-pass\" Authorization: Bearer header-token ",
            r#"{"access_token":"json-token","client_secret":"client-secret"} "#,
            "sk-openai-key-1234567890 ",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.c2lnbmF0dXJlLTEyMzQ1Njc4OTA ",
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$hash-value"
        );
        let redacted = redact_sensitive(value);

        for secret in [
            "url-pass",
            "query-token",
            "plain-pass",
            "header-token",
            "json-token",
            "client-secret",
            "sk-openai-key-1234567890",
            "eyJhbGciOiJIUzI1NiJ9",
            "$argon2id$v=19",
            "c2FsdA$hash-value",
        ] {
            assert!(!redacted.contains(secret), " leaked {secret}: {redacted}");
        }
        assert!(redacted.contains("postgres://app:[REDACTED]@localhost:5432/app"));
        assert!(redacted.contains("[REDACTED]"));
    }

    #[test]
    fn redacts_private_key_blocks() {
        let value = "-----BEGIN PRIVATE KEY-----\nprivate-body\n-----END PRIVATE KEY-----\nfailed";
        let redacted = redact_sensitive(value);
        assert!(!redacted.contains("private-body"));
        assert!(redacted.contains("[REDACTED PRIVATE KEY]"));
        assert!(redacted.contains("failed"));
    }

    #[tokio::test]
    async fn internal_error_response_stays_generic_and_carries_private_detail() {
        let response = AppError::internal("database password=super-secret").into_response();
        let detail = response
            .extensions()
            .get::<InternalErrorDetail>()
            .cloned()
            .expect("internal detail extension");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();

        assert_eq!(
            detail.summary,
            "Internal server error: database password=[REDACTED]"
        );
        assert!(detail.detail.contains("[internal_error]"));
        assert!(detail.detail.contains("[backtrace]"));
        assert!(!detail.detail.contains("super-secret"));
        assert!(body.contains("服务器内部错误，请稍后重试"));
        assert!(!body.contains("super-secret"));
        assert!(!body.contains("backtrace"));
    }

    #[tokio::test]
    async fn database_error_records_origin_and_keeps_response_redacted() {
        let response = AppError::from(sea_orm::DbErr::Custom(
            "connection token=db-token failed".to_string(),
        ))
        .into_response();
        let detail = response
            .extensions()
            .get::<InternalErrorDetail>()
            .cloned()
            .unwrap();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(detail.summary.contains("Database error"));
        assert!(detail.detail.contains("connection token=[REDACTED] failed"));
        assert!(!detail.detail.contains("db-token"));
        assert!(detail.detail.contains("errors::tests"));
    }

    #[tokio::test]
    async fn client_error_does_not_attach_internal_detail() {
        let response = AppError::Validation("invalid input".to_string()).into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(response.extensions().get::<InternalErrorDetail>().is_none());
    }

    #[test]
    fn text_length_validation_counts_characters_not_bytes() {
        assert!(validate_max_length("姓名", &"字".repeat(21), 21).is_ok());
        let error = validate_max_length("姓名", &"字".repeat(22), 21).unwrap_err();
        assert!(error.to_string().contains("姓名不能超过 21 个字符"));
    }

    #[test]
    fn password_length_validation_supports_optional_update_values() {
        assert!(validate_password_length("", true).is_ok());
        assert!(validate_password_length("123456", false).is_ok());
        assert!(validate_password_length("12345", false).is_err());
        assert!(validate_password_length(&"x".repeat(256), false).is_err());
    }

    #[test]
    fn anyhow_conversion_preserves_error_chain() {
        let error = anyhow::anyhow!("inner cause").context("outer context");
        let detail =
            InternalErrorDetail::capture("Internal", AppError::from(error).to_string(), None);
        assert!(detail.detail.contains("outer context"));
        assert!(detail.detail.contains("inner cause"));
    }
}
