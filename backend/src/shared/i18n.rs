//! 后端多语言开关与响应本地化。
//!
//! 语言优先级：`lang` 查询参数 → `X-Language` 请求头 → `Accept-Language` → 默认语言。
//! 未启用 I18N_ENABLED 时始终返回中文，保证老客户端行为不变。

use crate::shared::config::I18nConfig;
use crate::shared::db::AppState;
use crate::shared::response::error_response;
use axum::body::{to_bytes, Body};
use axum::extract::Request;
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

const MAX_TRANSLATE_BODY_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    ZhCn,
    En,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct I18nConfigView {
    /// 后端是否按请求语言翻译响应消息。
    pub enabled: bool,
    /// 请求未指定语言时使用的语言。
    pub default_language: String,
    pub supported_languages: Vec<&'static str>,
}

pub fn config_view(config: &I18nConfig) -> I18nConfigView {
    I18nConfigView {
        enabled: config.enabled,
        default_language: config.default_language.clone(),
        supported_languages: vec!["zh-CN", "en"],
    }
}

pub async fn get_config(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> impl IntoResponse {
    crate::shared::response::ApiResponse::ok(config_view(&state.config.i18n))
}

fn normalize(raw: &str) -> Option<Language> {
    let raw = raw.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return None;
    }
    if raw == "en" || raw.starts_with("en-") || raw.starts_with("en_") {
        Some(Language::En)
    } else if raw == "zh" || raw.starts_with("zh-") || raw.starts_with("zh_") {
        Some(Language::ZhCn)
    } else {
        None
    }
}

fn query_language(uri: &Uri) -> Option<String> {
    uri.query().and_then(|query| {
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == "lang").then(|| value.replace('+', " "))
        })
    })
}

fn accept_language(headers: &HeaderMap) -> Option<Language> {
    let value = headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok()?;
    let mut choices = value
        .split(',')
        .filter_map(|choice| {
            let mut parts = choice.trim().split(';');
            let language = normalize(parts.next()?)?;
            let mut quality = 1.0_f32;
            for parameter in parts {
                if let Some(raw) = parameter.trim().strip_prefix("q=") {
                    quality = raw.parse().unwrap_or(0.0);
                }
            }
            Some((quality, language))
        })
        .collect::<Vec<_>>();
    choices.sort_by(|a, b| b.0.total_cmp(&a.0));
    choices
        .into_iter()
        .find(|(quality, _)| *quality > 0.0)
        .map(|(_, language)| language)
}

pub fn resolve_language(config: &I18nConfig, uri: &Uri, headers: &HeaderMap) -> Language {
    if !config.enabled {
        return Language::ZhCn;
    }
    query_language(uri)
        .as_deref()
        .and_then(normalize)
        .or_else(|| {
            headers
                .get("x-language")
                .and_then(|value| value.to_str().ok())
                .and_then(normalize)
        })
        .or_else(|| accept_language(headers))
        .unwrap_or_else(|| {
            if config
                .default_language
                .to_ascii_lowercase()
                .starts_with("en")
            {
                Language::En
            } else {
                Language::ZhCn
            }
        })
}

pub async fn middleware(
    axum::extract::State(state): axum::extract::State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let language = resolve_language(&state.config.i18n, request.uri(), request.headers());
    let response = next.run(request).await;
    if language == Language::ZhCn {
        return response;
    }
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if !is_json {
        return response;
    }
    // 只翻译长度已知且较小的 JSON。未知长度可能是流式响应，不能为了翻译全量缓冲。
    let response_len = response
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    if response_len == 0 || response_len > MAX_TRANSLATE_BODY_BYTES {
        return response;
    }

    let (mut parts, body) = response.into_parts();
    match to_bytes(body, MAX_TRANSLATE_BODY_BYTES as usize + 1).await {
        Ok(bytes) if bytes.len() <= MAX_TRANSLATE_BODY_BYTES as usize => {
            if let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) {
                let original = value.get("msg").and_then(Value::as_str).map(str::to_string);
                if let Some(original) = original {
                    let translated = crate::shared::translation::translate_message(
                        &state.sqlx_pool,
                        &state.translation_cache,
                        &state.config.i18n,
                        &original,
                        language.as_str(),
                    )
                    .await;
                    if translated != original {
                        value["msg"] = Value::String(translated.to_string());
                        parts.headers.remove(header::CONTENT_LENGTH);
                        return Response::from_parts(
                            parts,
                            Body::from(serde_json::to_vec(&value).unwrap_or_default()),
                        );
                    }
                }
            }
            Response::from_parts(parts, Body::from(bytes))
        }
        _ => error_response(StatusCode::BAD_GATEWAY, 502, "响应体读取失败，请稍后重试"),
    }
}

/// 同步兜底翻译；运行接口由中间件优先读取数据库译文与缓存。
#[cfg(test)]
pub fn translate(message: &str, language: Language) -> String {
    if language == Language::ZhCn {
        return message.to_string();
    }
    crate::shared::translation::builtin_translation(message).unwrap_or_else(|| message.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, HeaderValue};

    fn config(enabled: bool) -> I18nConfig {
        I18nConfig {
            enabled,
            default_language: "zh-CN".to_string(),
            auto_translate: false,
            translation_api_key: String::new(),
            translation_base_url: "https://api.openai.com/v1".to_string(),
            translation_model: "gpt-4o-mini".to_string(),
            translation_timeout_seconds: 20,
        }
    }

    #[test]
    fn language_priority_and_quality_are_respected() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_static("en;q=0.4,zh-CN;q=0.9"),
        );
        let uri = Uri::from_static("/api/platform/users?lang=en");
        assert_eq!(
            resolve_language(&config(true), &uri, &headers),
            Language::En
        );
        assert_eq!(
            resolve_language(&config(true), &Uri::from_static("/"), &headers),
            Language::ZhCn
        );
    }

    #[test]
    fn header_priority_and_default_language_are_respected() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_static("en-US,en;q=0.9"),
        );
        headers.insert("x-language", HeaderValue::from_static("zh-CN"));
        assert_eq!(
            resolve_language(&config(true), &Uri::from_static("/"), &headers),
            Language::ZhCn
        );
        assert_eq!(
            resolve_language(
                &I18nConfig {
                    enabled: true,
                    default_language: "en".to_string(),
                    auto_translate: false,
                    translation_api_key: String::new(),
                    translation_base_url: "https://api.openai.com/v1".to_string(),
                    translation_model: "gpt-4o-mini".to_string(),
                    translation_timeout_seconds: 20,
                },
                &Uri::from_static("/"),
                &HeaderMap::new()
            ),
            Language::En
        );
    }

    #[test]
    fn disabled_i18n_always_uses_chinese() {
        let uri = Uri::from_static("/?lang=en");
        let mut headers = HeaderMap::new();
        headers.insert("x-language", HeaderValue::from_static("en"));
        assert_eq!(
            resolve_language(&config(false), &uri, &headers),
            Language::ZhCn
        );
    }

    #[test]
    fn translates_common_and_dynamic_messages() {
        assert_eq!(
            translate("账号或密码错误", Language::En),
            "Invalid username or password"
        );
        assert_eq!(translate("用户不存在", Language::En), "User not found");
        assert_eq!(translate("业务自定义文案", Language::En), "业务自定义文案");
    }
}
