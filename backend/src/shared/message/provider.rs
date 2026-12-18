//! 消息投递渠道适配：企业微信机器人、钉钉机器人、阿里云短信、腾讯云短信。
//!
//! 配置来自 `system_settings.category = "message-push"`（Global），密钥经
//! `shared::crypto` 解密后传入；本模块只负责按渠道协议发送并返回结构化结果，
//! 不直接读写数据库，便于单测与 worker 复用。

use serde_json::{json, Value};
use sha2::Digest;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const PREVIEW_LIMIT: usize = 2000;
/// 微信 access_token 提前刷新余量，避免临界过期。
const WX_TOKEN_REFRESH_MARGIN: Duration = Duration::from_secs(300);

/// 收件人联系方式快照（来自 `message_recipients`）。
///
/// 机器人渠道（企业微信/钉钉）按群 webhook 发送；短信读取 `phone`，
/// 小程序订阅消息读取 `miniapp_openid`；其余字段为落库快照，供审计与后续定向渠道使用。
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct RecipientContact {
    pub user_id: i64,
    pub user_name: String,
    pub username: String,
    pub phone: String,
    pub email: String,
    pub wecom_userid: String,
    pub dingtalk_userid: String,
    pub miniapp_openid: String,
}

/// 一次渠道发送的结构化结果（worker 据此写日志与更新任务状态）。
#[derive(Debug, Clone)]
pub struct ProviderSendResult {
    pub success: bool,
    /// 网络 / 5xx / 限流等可重试错误为 true；参数或渠道业务拒绝为 false。
    pub retryable: bool,
    pub provider_message_id: String,
    pub error_code: String,
    pub error_message: String,
    pub http_status: Option<i32>,
    pub request_preview: String,
    pub response_preview: String,
    pub duration_ms: i64,
}

impl ProviderSendResult {
    fn success(
        provider_message_id: String,
        http_status: Option<i32>,
        request: String,
        response: String,
        duration_ms: i64,
    ) -> Self {
        Self {
            success: true,
            retryable: false,
            provider_message_id,
            error_code: String::new(),
            error_message: String::new(),
            http_status,
            request_preview: request,
            response_preview: response,
            duration_ms,
        }
    }

    fn failure(
        retryable: bool,
        error_code: impl Into<String>,
        error_message: impl Into<String>,
        http_status: Option<i32>,
        request: String,
        response: String,
        duration_ms: i64,
    ) -> Self {
        Self {
            success: false,
            retryable,
            provider_message_id: String::new(),
            error_code: error_code.into(),
            error_message: error_message.into(),
            http_status,
            request_preview: request,
            response_preview: response,
            duration_ms,
        }
    }
}

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn text(config: &Value, key: &str) -> String {
    config
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_default()
}

fn json_preview(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    truncate(&text, PREVIEW_LIMIT)
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value.chars().take(max).collect::<String>() + "…"
    }
}

/// 发送一条消息到指定渠道。`variables` 用于短信模板参数。
pub async fn send_channel(
    channel: &str,
    config: &Value,
    contact: &RecipientContact,
    title: &str,
    content: &str,
    variables: &Value,
) -> ProviderSendResult {
    let started = Instant::now();
    match channel {
        "wecom" => send_wecom(config, title, content, started).await,
        "dingtalk" => send_dingtalk(config, title, content, started).await,
        "sms" => send_sms(config, contact, title, content, variables, started).await,
        "miniapp" => send_miniapp(config, contact, title, content, variables, started).await,
        other => ProviderSendResult::failure(
            false,
            "unsupported_channel",
            format!("不支持的投递渠道：{other}"),
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        ),
    }
}

/// 通道连通性测试。`recipient` 对短信为可选手机号；机器人渠道直接发送测试消息。
pub async fn test_channel(
    channel: &str,
    config: &Value,
    recipient: Option<&str>,
) -> ProviderSendResult {
    let started = Instant::now();
    let title = "消息中心通道测试";
    let content = "这是一条来自消息中心的连通性测试消息。";
    match channel {
        "wecom" => send_wecom(config, title, content, started).await,
        "dingtalk" => send_dingtalk(config, title, content, started).await,
        "sms" => {
            let contact = RecipientContact {
                phone: recipient.unwrap_or_default().to_string(),
                ..RecipientContact::default()
            };
            if contact.phone.is_empty() {
                // 未提供测试手机号时仅校验配置完整性，不实际发送。
                let missing = validate_sms_config(config);
                let duration = started.elapsed().as_millis() as i64;
                if let Some(field) = missing {
                    return ProviderSendResult::failure(
                        false,
                        "config_invalid",
                        format!("短信配置缺少字段：{field}"),
                        None,
                        String::new(),
                        String::new(),
                        duration,
                    );
                }
                return ProviderSendResult::success(
                    String::new(),
                    None,
                    String::new(),
                    "配置校验通过（未提供测试手机号，未实际发送）".to_string(),
                    duration,
                );
            }
            send_sms(config, &contact, title, content, &json!({}), started).await
        }
        "miniapp" => {
            let openid = recipient.unwrap_or_default().trim().to_string();
            if openid.is_empty() {
                // 未提供测试 openid 时仅校验配置完整性，不实际发送（订阅消息必须按 openid 定向）。
                let missing = validate_miniapp_config(config);
                let duration = started.elapsed().as_millis() as i64;
                if let Some(field) = missing {
                    return ProviderSendResult::failure(
                        false,
                        "config_invalid",
                        format!("小程序订阅消息配置缺少字段：{field}"),
                        None,
                        String::new(),
                        String::new(),
                        duration,
                    );
                }
                return ProviderSendResult::success(
                    String::new(),
                    None,
                    String::new(),
                    "配置校验通过（未提供测试 openid，未实际发送）".to_string(),
                    duration,
                );
            }
            let contact = RecipientContact {
                miniapp_openid: openid,
                ..RecipientContact::default()
            };
            send_miniapp(config, &contact, title, content, &json!({}), started).await
        }
        other => ProviderSendResult::failure(
            false,
            "unsupported_channel",
            format!("不支持的投递渠道：{other}"),
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        ),
    }
}

// ============================================================================
// 企业微信机器人
// ============================================================================

async fn send_wecom(
    config: &Value,
    title: &str,
    content: &str,
    started: Instant,
) -> ProviderSendResult {
    let webhook = text(config, "webhook");
    if webhook.is_empty() {
        return ProviderSendResult::failure(
            false,
            "config_missing",
            "未配置企业微信机器人 webhook",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let payload = json!({
        "msgtype": "text",
        "text": { "content": format!("{title}\n{content}") }
    });
    let request_preview = json_preview(&payload);
    let client = http_client();
    let response = client.post(&webhook).json(&payload).send().await;
    let duration = started.elapsed().as_millis() as i64;
    match response {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let errcode = parsed["errcode"].as_i64().unwrap_or(-1);
            if status.is_success() && errcode == 0 {
                ProviderSendResult::success(
                    parsed["msgid"].as_str().unwrap_or_default().to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            } else {
                ProviderSendResult::failure(
                    status.is_server_error(),
                    format!("wecom_{errcode}"),
                    parsed["errmsg"]
                        .as_str()
                        .unwrap_or("企业微信返回失败")
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            }
        }
        Err(error) => ProviderSendResult::failure(
            true,
            "network_error",
            format!("企业微信请求失败：{error}"),
            None,
            request_preview,
            String::new(),
            duration,
        ),
    }
}

// ============================================================================
// 钉钉机器人
// ============================================================================

async fn send_dingtalk(
    config: &Value,
    title: &str,
    content: &str,
    started: Instant,
) -> ProviderSendResult {
    let webhook = text(config, "webhook");
    if webhook.is_empty() {
        return ProviderSendResult::failure(
            false,
            "config_missing",
            "未配置钉钉机器人 webhook",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let mut url = webhook.clone();
    let secret = text(config, "secret");
    if !secret.is_empty() {
        let timestamp = chrono::Utc::now().timestamp_millis();
        let string_to_sign = format!("{timestamp}\n{secret}");
        use hmac::Mac;
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes())
            .map_err(|_| ())
            .unwrap_or_else(|_| unreachable!("HMAC 接受任意长度密钥"));
        mac.update(string_to_sign.as_bytes());
        let sign = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            mac.finalize().into_bytes(),
        );
        let separator = if url.contains('?') { '&' } else { '?' };
        url = format!(
            "{url}{separator}timestamp={timestamp}&sign={}",
            url_encode(&sign)
        );
    }
    let payload = json!({
        "msgtype": "text",
        "text": { "content": format!("{title}\n{content}") }
    });
    let request_preview = json_preview(&payload);
    let client = http_client();
    let response = client.post(&url).json(&payload).send().await;
    let duration = started.elapsed().as_millis() as i64;
    match response {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let errcode = parsed["errcode"].as_i64().unwrap_or(-1);
            if status.is_success() && errcode == 0 {
                ProviderSendResult::success(
                    parsed["processQueryKey"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            } else {
                ProviderSendResult::failure(
                    status.is_server_error(),
                    format!("dingtalk_{errcode}"),
                    parsed["errmsg"]
                        .as_str()
                        .unwrap_or("钉钉返回失败")
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            }
        }
        Err(error) => ProviderSendResult::failure(
            true,
            "network_error",
            format!("钉钉请求失败：{error}"),
            None,
            request_preview,
            String::new(),
            duration,
        ),
    }
}

// ============================================================================
// 短信（阿里云 / 腾讯云）
// ============================================================================

fn validate_sms_config(config: &Value) -> Option<&'static str> {
    let provider = text(config, "provider");
    match provider.as_str() {
        "tencent" => {
            for key in [
                "secret_id",
                "secret_key",
                "sdk_app_id",
                "sign_name",
                "template_code",
            ] {
                if text(config, key).is_empty() {
                    return Some(key);
                }
            }
        }
        _ => {
            for key in [
                "access_key_id",
                "access_key_secret",
                "sign_name",
                "template_code",
            ] {
                if text(config, key).is_empty() {
                    return Some(key);
                }
            }
        }
    }
    None
}

async fn send_sms(
    config: &Value,
    contact: &RecipientContact,
    _title: &str,
    _content: &str,
    variables: &Value,
    started: Instant,
) -> ProviderSendResult {
    if contact.phone.is_empty() {
        return ProviderSendResult::failure(
            false,
            "missing_phone",
            "收件人缺少手机号，无法发送短信",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let provider = text(config, "provider");
    if provider == "tencent" {
        send_tencent(config, contact, variables, started).await
    } else {
        send_aliyun(config, contact, variables, started).await
    }
}

async fn send_aliyun(
    config: &Value,
    contact: &RecipientContact,
    variables: &Value,
    started: Instant,
) -> ProviderSendResult {
    use hmac::Mac;
    let access_key = text(config, "access_key_id");
    let secret = text(config, "access_key_secret");
    let sign_name = text(config, "sign_name");
    let template_code = text(config, "template_code");
    if access_key.is_empty()
        || secret.is_empty()
        || sign_name.is_empty()
        || template_code.is_empty()
    {
        return ProviderSendResult::failure(
            false,
            "config_missing",
            "阿里云短信配置不完整（access_key_id/access_key_secret/sign_name/template_code）",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let mut params: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::from([
            ("AccessKeyId".to_string(), access_key),
            ("Action".to_string(), "SendSms".to_string()),
            ("Format".to_string(), "JSON".to_string()),
            ("PhoneNumbers".to_string(), contact.phone.clone()),
            ("RegionId".to_string(), "cn-hangzhou".to_string()),
            ("SignName".to_string(), sign_name),
            ("TemplateCode".to_string(), template_code.clone()),
            ("TemplateParam".to_string(), variables.to_string()),
            (
                "Timestamp".to_string(),
                chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            ),
            ("Version".to_string(), "2017-05-25".to_string()),
            ("SignatureMethod".to_string(), "HMAC-SHA1".to_string()),
            ("SignatureVersion".to_string(), "1.0".to_string()),
            (
                "SignatureNonce".to_string(),
                uuid::Uuid::new_v4().simple().to_string(),
            ),
        ]);
    let canonical = params
        .iter()
        .map(|(key, value)| format!("{}={}", url_encode(key), url_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    let string_to_sign = format!("GET&%2F&{}", url_encode(&canonical));
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(format!("{secret}&").as_bytes())
        .expect("HMAC 接受任意长度密钥");
    mac.update(string_to_sign.as_bytes());
    let signature = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        mac.finalize().into_bytes(),
    );
    params.insert("Signature".to_string(), signature);
    let request_preview = json_preview(&json!({
        "Action": "SendSms",
        "PhoneNumbers": contact.phone,
        "TemplateCode": template_code,
        "TemplateParam": variables,
    }));
    let client = http_client();
    let response = client
        .get("https://dysmsapi.aliyuncs.com/")
        .query(&params)
        .send()
        .await;
    let duration = started.elapsed().as_millis() as i64;
    match response {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            if status.is_success() && parsed["Code"].as_str() == Some("OK") {
                ProviderSendResult::success(
                    parsed["BizId"].as_str().unwrap_or_default().to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            } else {
                ProviderSendResult::failure(
                    status.is_server_error(),
                    parsed["Code"]
                        .as_str()
                        .unwrap_or("aliyun_sms_failed")
                        .to_string(),
                    parsed["Message"]
                        .as_str()
                        .unwrap_or("阿里云短信发送失败")
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            }
        }
        Err(error) => ProviderSendResult::failure(
            true,
            "network_error",
            format!("阿里云短信请求失败：{error}"),
            None,
            request_preview,
            String::new(),
            duration,
        ),
    }
}

async fn send_tencent(
    config: &Value,
    contact: &RecipientContact,
    variables: &Value,
    started: Instant,
) -> ProviderSendResult {
    let secret_id = text(config, "secret_id");
    let secret_key = text(config, "secret_key");
    let sdk_app_id = text(config, "sdk_app_id");
    let sign_name = text(config, "sign_name");
    let template_id = text(config, "template_code");
    if secret_id.is_empty()
        || secret_key.is_empty()
        || sdk_app_id.is_empty()
        || sign_name.is_empty()
        || template_id.is_empty()
    {
        return ProviderSendResult::failure(
            false,
            "config_missing",
            "腾讯云短信配置不完整（secret_id/secret_key/sdk_app_id/sign_name/template_code）",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let region = "ap-guangzhou";
    let now = chrono::Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let timestamp = now.timestamp();
    let template_params = variables
        .as_object()
        .map(|values| {
            values
                .values()
                .map(|value| match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let payload = json!({
        "PhoneNumberSet": [format!("+{}", contact.phone.trim_start_matches('+'))],
        "SmsSdkAppId": sdk_app_id,
        "SignName": sign_name,
        "TemplateId": template_id,
        "TemplateParamSet": template_params,
    });
    let payload_text = serde_json::to_string(&payload).unwrap_or_default();
    let canonical_request = format!(
        "POST\n/\n\ncontent-type:application/json; charset=utf-8\nhost:sms.tencentcloudapi.com\nx-tc-action:sendsms\n\ncontent-type;host;x-tc-action\n{}",
        hex(&sha2::Sha256::digest(payload_text.as_bytes()))
    );
    let scope = format!("{date}/sms/tc3_request");
    let string_to_sign = format!(
        "TC3-HMAC-SHA256\n{timestamp}\n{scope}\n{}",
        hex(&sha2::Sha256::digest(canonical_request.as_bytes()))
    );
    let secret_date = hmac_sha256(format!("TC3{secret_key}").as_bytes(), &date);
    let secret_service = hmac_sha256(&secret_date, "sms");
    let secret_signing = hmac_sha256(&secret_service, "tc3_request");
    let signature = hex(&hmac_sha256(&secret_signing, &string_to_sign));
    let authorization = format!(
        "TC3-HMAC-SHA256 Credential={secret_id}/{scope}, SignedHeaders=content-type;host;x-tc-action, Signature={signature}"
    );
    let request_preview = json_preview(&payload);
    let client = http_client();
    let response = client
        .post("https://sms.tencentcloudapi.com/")
        .header("Content-Type", "application/json; charset=utf-8")
        .header("Host", "sms.tencentcloudapi.com")
        .header("X-TC-Action", "SendSms")
        .header("X-TC-Version", "2021-01-11")
        .header("X-TC-Timestamp", timestamp)
        .header("X-TC-Region", region)
        .header("Authorization", authorization)
        .body(payload_text)
        .send()
        .await;
    let duration = started.elapsed().as_millis() as i64;
    match response {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let send_statuses = parsed["Response"]["SendStatusSet"].as_array();
            let ok = status.is_success()
                && parsed["Response"].is_object()
                && !parsed["Response"]["Error"].is_object()
                && send_statuses.is_some_and(|items| {
                    !items.is_empty() && items.iter().all(|item| item["Code"] == "Ok")
                });
            if ok {
                ProviderSendResult::success(
                    parsed["Response"]["SerialNo"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            } else {
                let error_code = parsed["Response"]["Error"]["Code"]
                    .as_str()
                    .or_else(|| {
                        send_statuses
                            .and_then(|items| items.first())
                            .and_then(|item| item["Code"].as_str())
                    })
                    .unwrap_or("tencent_sms_failed")
                    .to_string();
                let error_message = parsed["Response"]["Error"]["Message"]
                    .as_str()
                    .or_else(|| {
                        send_statuses
                            .and_then(|items| items.first())
                            .and_then(|item| item["Message"].as_str())
                    })
                    .unwrap_or("腾讯云短信发送失败")
                    .to_string();
                ProviderSendResult::failure(
                    status.is_server_error(),
                    error_code,
                    error_message,
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            }
        }
        Err(error) => ProviderSendResult::failure(
            true,
            "network_error",
            format!("腾讯云短信请求失败：{error}"),
            None,
            request_preview,
            String::new(),
            duration,
        ),
    }
}

// ============================================================================
// 小程序订阅消息（微信 cgi-bin/message/subscribe/send）
// ============================================================================

/// 进程内 access_token 缓存（按 appid 区分；多实例各自缓存，过期自动刷新）。
struct WxTokenCache {
    app_id: String,
    token: String,
    expires_at: Instant,
}

static WX_TOKEN_CACHE: OnceLock<tokio::sync::Mutex<Option<WxTokenCache>>> = OnceLock::new();

fn wx_token_cache() -> &'static tokio::sync::Mutex<Option<WxTokenCache>> {
    WX_TOKEN_CACHE.get_or_init(|| tokio::sync::Mutex::new(None))
}

fn validate_miniapp_config(config: &Value) -> Option<&'static str> {
    for key in ["app_id", "app_secret"] {
        if text(config, key).is_empty() {
            return Some(key);
        }
    }
    // 多模板形态：顶层 template_id 可空，但 templates 数组里至少要有一个带 template_id 的条目。
    if text(config, "template_id").is_empty() && !has_usable_template(config) {
        return Some("template_id");
    }
    None
}

/// templates 数组中是否存在至少一个填写了 template_id 的条目（不校验 enabled，避免配置了但未启用时误报缺字段）。
fn has_usable_template(config: &Value) -> bool {
    config
        .get("templates")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| !text(item, "template_id").is_empty())
        })
}

/// 发送一条小程序订阅消息。订阅消息必须按收件人 `openid` 定向，且用户需在小程序端授权订阅。
async fn send_miniapp(
    config: &Value,
    contact: &RecipientContact,
    title: &str,
    content: &str,
    variables: &Value,
    started: Instant,
) -> ProviderSendResult {
    let openid = contact.miniapp_openid.trim();
    if openid.is_empty() {
        return ProviderSendResult::failure(
            false,
            "missing_openid",
            "收件人缺少小程序 openid，无法发送订阅消息",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let app_id = text(config, "app_id");
    let app_secret = text(config, "app_secret");
    if let Some(field) = validate_miniapp_config(config) {
        return ProviderSendResult::failure(
            false,
            "config_missing",
            format!("小程序订阅消息配置不完整（缺少 {field}）"),
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let selection = resolve_miniapp_template(config);
    if selection.template_id.is_empty() {
        return ProviderSendResult::failure(
            false,
            "config_missing",
            "小程序订阅消息未配置可用模板（template_id 或 templates[].template_id）",
            None,
            String::new(),
            String::new(),
            started.elapsed().as_millis() as i64,
        );
    }
    let template_id = selection.template_id;
    let page = selection.page;
    let state = selection.state;
    let field_map = selection.field_map;
    let data = build_subscribe_data(title, content, variables, &field_map);

    let mut token = match get_wx_access_token(&app_id, &app_secret, false).await {
        Ok(token) => token,
        Err(result) => return result,
    };
    // access_token 失效（40001/40014/42001）时强制刷新一次并重试，避免缓存脏 token 直接失败。
    let mut refreshed = false;
    loop {
        // page 为可选字段，留空时省略，避免空字符串被微信判为参数错误。
        let mut payload_map = serde_json::Map::new();
        payload_map.insert("touser".to_string(), json!(openid));
        payload_map.insert("template_id".to_string(), json!(template_id));
        if !page.is_empty() {
            payload_map.insert("page".to_string(), json!(page));
        }
        payload_map.insert("miniprogram_state".to_string(), json!(state));
        payload_map.insert("lang".to_string(), json!("zh_CN"));
        payload_map.insert("data".to_string(), data.clone());
        let payload = Value::Object(payload_map);
        let request_preview = json_preview(&payload);
        let url = format!(
            "https://api.weixin.qq.com/cgi-bin/message/subscribe/send?access_token={token}"
        );
        let response = http_client().post(&url).json(&payload).send().await;
        let duration = started.elapsed().as_millis() as i64;
        return match response {
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let errcode = parsed["errcode"].as_i64().unwrap_or(-1);
                if status.is_success() && errcode == 0 {
                    return ProviderSendResult::success(
                        parsed["msgid"].as_str().unwrap_or_default().to_string(),
                        Some(status.as_u16() as i32),
                        request_preview,
                        truncate(&body, PREVIEW_LIMIT),
                        duration,
                    );
                }
                if matches!(errcode, 40001 | 40014 | 42001) && !refreshed {
                    refreshed = true;
                    match get_wx_access_token(&app_id, &app_secret, true).await {
                        Ok(new_token) => {
                            token = new_token;
                            continue;
                        }
                        Err(result) => return result,
                    }
                }
                // 43101 用户未订阅/拒绝、40003 openid 无效、47003 模板参数错误等为不可重试的业务拒绝；
                // 网络/5xx/限流/token 类错误可重试。
                let retryable = status.is_server_error()
                    || matches!(errcode, -1 | 40001 | 40014 | 42001 | 45009 | 45011);
                ProviderSendResult::failure(
                    retryable,
                    format!("miniapp_{errcode}"),
                    parsed["errmsg"]
                        .as_str()
                        .unwrap_or("小程序订阅消息发送失败")
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                )
            }
            Err(error) => ProviderSendResult::failure(
                true,
                "network_error",
                format!("小程序订阅消息请求失败：{error}"),
                None,
                request_preview,
                String::new(),
                duration,
            ),
        };
    }
}

/// 获取（并缓存）微信小程序全局 access_token；`force` 用于失效后强制刷新。
async fn get_wx_access_token(
    app_id: &str,
    app_secret: &str,
    force: bool,
) -> Result<String, ProviderSendResult> {
    let cache = wx_token_cache();
    if !force {
        let guard = cache.lock().await;
        if let Some(cached) = guard.as_ref() {
            if cached.app_id == app_id && cached.expires_at > Instant::now() {
                return Ok(cached.token.clone());
            }
        }
    }
    let mut guard = cache.lock().await;
    // 双重检查：等待锁期间可能已被其他协程刷新。
    if !force {
        if let Some(cached) = guard.as_ref() {
            if cached.app_id == app_id && cached.expires_at > Instant::now() {
                return Ok(cached.token.clone());
            }
        }
    }
    let url = format!(
        "https://api.weixin.qq.com/cgi-bin/token?grant_type=client_credential&appid={}&secret={}",
        url_encode(app_id),
        url_encode(app_secret)
    );
    // 预览中脱敏 secret，避免把凭据写进投递日志。
    let request_preview = json_preview(&json!({
        "grant_type": "client_credential",
        "appid": app_id,
        "secret": "***",
    }));
    let started = Instant::now();
    let response = http_client().get(&url).send().await;
    let duration = started.elapsed().as_millis() as i64;
    match response {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            if status.is_success() && parsed["access_token"].as_str().is_some() {
                let token = parsed["access_token"].as_str().unwrap_or_default().to_string();
                let expires_in = parsed["expires_in"].as_u64().unwrap_or(7200);
                let ttl = Duration::from_secs(expires_in.max(60)).saturating_sub(WX_TOKEN_REFRESH_MARGIN);
                *guard = Some(WxTokenCache {
                    app_id: app_id.to_string(),
                    token: token.clone(),
                    expires_at: Instant::now() + ttl,
                });
                Ok(token)
            } else {
                let errcode = parsed["errcode"].as_i64().unwrap_or(-1);
                Err(ProviderSendResult::failure(
                    status.is_server_error() || matches!(errcode, -1 | 45009),
                    format!("miniapp_token_{errcode}"),
                    parsed["errmsg"]
                        .as_str()
                        .unwrap_or("获取小程序 access_token 失败")
                        .to_string(),
                    Some(status.as_u16() as i32),
                    request_preview,
                    truncate(&body, PREVIEW_LIMIT),
                    duration,
                ))
            }
        }
        Err(error) => Err(ProviderSendResult::failure(
            true,
            "network_error",
            format!("获取小程序 access_token 请求失败：{error}"),
            None,
            request_preview,
            String::new(),
            duration,
        )),
    }
}

/// 本次发送实际使用的小程序模板配置（多模板选择结果）。
#[derive(Debug, Clone)]
pub struct MiniappTemplateSelection {
    pub template_id: String,
    pub page: String,
    pub state: String,
    pub field_map: std::collections::BTreeMap<String, String>,
}

fn normalize_miniapp_state(raw: &str) -> String {
    match raw.trim() {
        "trial" => "trial".to_string(),
        "developer" => "developer".to_string(),
        _ => "formal".to_string(),
    }
}

/// 从 miniapp 通道配置中解析本次发送模板。选择优先级：
/// 1. `template_code` 显式指定（发布快照裁剪时注入，或测试/回退路径指定）；
/// 2. 顶层 `template_id`（旧单模板配置，或发布期把选中模板提升到顶层后的快照）；
/// 3. `templates` 数组中 `is_default=true` 的启用项；
/// 4. `templates` 数组中第一个启用且有 template_id 的项；
/// 5. `templates` 数组中第一个有 template_id 的项（兜底，含未启用）。
/// 模板条目内的 page/state/field_map 优先于通道顶层默认值。
fn resolve_miniapp_template(config: &Value) -> MiniappTemplateSelection {
    let top_template_id = text(config, "template_id");
    let top_page = text(config, "page");
    let top_state = normalize_miniapp_state(&text(config, "miniprogram_state"));
    let top_field_map = parse_field_map(config.get("field_map"));
    let templates = config.get("templates").and_then(Value::as_array);

    let mut selected: Option<&Value> = None;
    // 1. 显式 code（仅在 templates 数组中匹配）。
    if let Some(code) = config
        .get("template_code")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        if let Some(items) = templates {
            selected = items.iter().find(|item| {
                item.get("code")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    == Some(code)
            });
        }
    }
    // 2. 配置了 templates 数组时以模板数组为准（多模板新模型）；仅当数组为空/无可用条目时，
    //    才回退顶层 template_id（旧单模板配置）。发布裁剪快照会注入 template_code，优先走第 1 步。
    if selected.is_none() {
        if let Some(items) = templates {
            let enabled = |item: &Value| {
                item.get("enabled").and_then(Value::as_bool).unwrap_or(true)
            };
            let is_default = |item: &Value| {
                item.get("is_default").and_then(Value::as_bool).unwrap_or(false)
            };
            selected = items
                .iter()
                .find(|item| enabled(item) && is_default(item))
                .or_else(|| {
                    items
                        .iter()
                        .find(|item| enabled(item) && !text(item, "template_id").is_empty())
                })
                .or_else(|| items.iter().find(|item| !text(item, "template_id").is_empty()));
        }
    }

    let mut template_id = top_template_id;
    let mut page = top_page;
    let mut state = top_state;
    let mut field_map = top_field_map;
    if let Some(item) = selected {
        let id = text(item, "template_id");
        if !id.is_empty() {
            template_id = id;
        }
        let item_page = text(item, "page");
        if !item_page.is_empty() {
            page = item_page;
        }
        let item_state = text(item, "miniprogram_state");
        if !item_state.is_empty() {
            state = normalize_miniapp_state(&item_state);
        }
        // 条目显式配置了 field_map（对象或 JSON 字符串）时覆盖顶层；缺失则沿用顶层/默认。
        if item.get("field_map").is_some() {
            field_map = parse_field_map(item.get("field_map"));
        }
    }

    MiniappTemplateSelection {
        template_id,
        page,
        state,
        field_map,
    }
}

/// 解析模板字段映射：业务变量名 → 微信模板字段 key（如 `{"title":"thing1"}`）。
/// 兼容 JSON 对象与 JSON 字符串两种配置形态；为空时使用默认 title/content → thing1/thing2。
fn parse_field_map(value: Option<&Value>) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    if let Some(value) = value {
        let parsed: Value = match value {
            Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
            other => other.clone(),
        };
        if let Some(object) = parsed.as_object() {
            for (source, target) in object {
                if let Some(target) = target.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    map.insert(source.trim().to_string(), target.to_string());
                }
            }
        }
    }
    if map.is_empty() {
        map.insert("title".to_string(), "thing1".to_string());
        map.insert("content".to_string(), "thing2".to_string());
    }
    map
}

/// 构造微信订阅消息 `data`。
/// - 若 `variables` 本身就是微信 data 结构（每个值为 `{"value": ...}`），原样透传；
/// - 否则按 field_map 从 variables（或标题/正文兜底）取值并按字段类型长度截断。
fn build_subscribe_data(
    title: &str,
    content: &str,
    variables: &Value,
    field_map: &std::collections::BTreeMap<String, String>,
) -> Value {
    if let Some(object) = variables.as_object() {
        if !object.is_empty()
            && object
                .values()
                .all(|item| item.as_object().is_some_and(|inner| inner.contains_key("value")))
        {
            return variables.clone();
        }
    }
    let mut data = serde_json::Map::new();
    for (source, template_key) in field_map {
        let raw = if let Some(value) = variables.get(source) {
            scalar_to_string(value)
        } else if source == "title" {
            title.to_string()
        } else if source == "content" {
            content.to_string()
        } else {
            String::new()
        };
        if raw.trim().is_empty() {
            continue;
        }
        let value = truncate_chars(&raw, wx_field_max_len(template_key));
        data.insert(template_key.clone(), json!({ "value": value }));
    }
    Value::Object(data)
}

fn scalar_to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 微信订阅消息字段长度上限（按模板字段类型前缀推断，单位为字符）。
fn wx_field_max_len(template_key: &str) -> usize {
    let key = template_key.to_ascii_lowercase();
    if key.starts_with("thing") {
        20
    } else if key.starts_with("phrase") {
        5
    } else if key.starts_with("character_string") {
        32
    } else if key.starts_with("time") || key.starts_with("date") {
        24
    } else if key.starts_with("number") || key.starts_with("amount") {
        32
    } else {
        20
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value.chars().take(max).collect::<String>()
    }
}

fn hmac_sha256(key: &[u8], value: &str) -> Vec<u8> {
    use hmac::Mac;
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(value.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// RFC3986 百分号编码（与阿里云签名要求一致）。
fn url_encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte as char);
        } else {
            output.push('%');
            output.push(HEX[(byte >> 4) as usize] as char);
            output.push(HEX[(byte & 15) as usize] as char);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_matches_rfc3986() {
        assert_eq!(url_encode("a b+c/中"), "a%20b%2Bc%2F%E4%B8%AD");
    }

    #[test]
    fn sms_config_validation_distinguishes_providers() {
        assert_eq!(
            validate_sms_config(&json!({"provider": "aliyun"})),
            Some("access_key_id")
        );
        assert_eq!(
            validate_sms_config(&json!({
                "provider": "tencent",
                "secret_id": "s",
                "secret_key": "k",
                "sdk_app_id": "a",
                "sign_name": "n",
                "template_code": "t"
            })),
            None
        );
    }

    #[test]
    fn miniapp_config_validation_requires_app_id_secret_template() {
        assert_eq!(
            validate_miniapp_config(&json!({"app_id": "wx", "app_secret": "s"})),
            Some("template_id")
        );
        assert_eq!(
            validate_miniapp_config(&json!({
                "app_id": "wx",
                "app_secret": "s",
                "template_id": "t"
            })),
            None
        );
    }

    #[test]
    fn miniapp_validation_accepts_templates_array() {
        // 顶层无 template_id，但 templates 数组有可用条目即视为配置完整。
        assert_eq!(
            validate_miniapp_config(&json!({
                "app_id": "wx",
                "app_secret": "s",
                "templates": [{"code": "a", "template_id": "t-a"}]
            })),
            None
        );
        // templates 条目缺少 template_id 时仍报缺字段。
        assert_eq!(
            validate_miniapp_config(&json!({
                "app_id": "wx",
                "app_secret": "s",
                "templates": [{"code": "a"}]
            })),
            Some("template_id")
        );
    }

    #[test]
    fn miniapp_resolve_uses_top_level_legacy_template() {
        let cfg = json!({
            "app_id": "wx",
            "app_secret": "s",
            "template_id": "top-tpl",
            "page": "pages/top",
            "miniprogram_state": "trial",
            "field_map": {"title": "thing9"}
        });
        let sel = resolve_miniapp_template(&cfg);
        assert_eq!(sel.template_id, "top-tpl");
        assert_eq!(sel.page, "pages/top");
        assert_eq!(sel.state, "trial");
        assert_eq!(sel.field_map.get("title").map(String::as_str), Some("thing9"));
    }

    #[test]
    fn miniapp_resolve_picks_template_by_code_and_overrides_fields() {
        let cfg = json!({
            "app_id": "wx",
            "app_secret": "s",
            "template_code": "order_done",
            "templates": [
                {"code": "other", "name": "其他", "template_id": "t-other", "page": "p/other", "enabled": true},
                {"code": "order_done", "name": "订单完成", "template_id": "t-order",
                 "page": "pages/order/detail", "miniprogram_state": "formal",
                 "field_map": {"title": "thing1", "content": "thing2", "weight": "amount3"}, "enabled": true}
            ]
        });
        let sel = resolve_miniapp_template(&cfg);
        assert_eq!(sel.template_id, "t-order");
        assert_eq!(sel.page, "pages/order/detail");
        assert_eq!(sel.state, "formal");
        assert_eq!(sel.field_map.get("weight").map(String::as_str), Some("amount3"));
    }

    #[test]
    fn miniapp_resolve_falls_back_to_default_then_first_enabled() {
        // 无 code、无顶层：is_default 优先。
        let cfg = json!({
            "templates": [
                {"code": "a", "template_id": "t-a", "enabled": true},
                {"code": "b", "template_id": "t-b", "enabled": true, "is_default": true}
            ]
        });
        assert_eq!(resolve_miniapp_template(&cfg).template_id, "t-b");

        // 无 default：跳过 disabled，取第一个启用项。
        let cfg2 = json!({
            "templates": [
                {"code": "a", "template_id": "t-a", "enabled": false},
                {"code": "b", "template_id": "t-b", "enabled": true}
            ]
        });
        assert_eq!(resolve_miniapp_template(&cfg2).template_id, "t-b");
    }

    #[test]
    fn miniapp_resolve_templates_take_precedence_over_legacy_top_level() {
        // 新模型 templates 与残留顶层 template_id 并存时，以 templates 默认项为准。
        let cfg = json!({
            "template_id": "legacy-top",
            "templates": [
                {"code": "a", "template_id": "t-a", "enabled": true, "is_default": true}
            ]
        });
        assert_eq!(resolve_miniapp_template(&cfg).template_id, "t-a");
    }

    #[test]
    fn field_map_defaults_and_accepts_object_or_json_string() {
        let default_map = parse_field_map(None);
        assert_eq!(default_map.get("title").map(String::as_str), Some("thing1"));
        assert_eq!(default_map.get("content").map(String::as_str), Some("thing2"));

        let object_map = parse_field_map(Some(&json!({"title": "thing3", "content": "thing4"})));
        assert_eq!(object_map.get("title").map(String::as_str), Some("thing3"));

        let string_map = parse_field_map(Some(&Value::String(
            r#"{"title":"thing5"}"#.to_string(),
        )));
        assert_eq!(string_map.get("title").map(String::as_str), Some("thing5"));
        // 非法 JSON 字符串回退默认映射。
        let fallback = parse_field_map(Some(&Value::String("not-json".to_string())));
        assert_eq!(fallback.get("title").map(String::as_str), Some("thing1"));
    }

    #[test]
    fn subscribe_data_maps_title_content_and_truncates() {
        let map = parse_field_map(None);
        let data = build_subscribe_data("标题", "正文内容", &json!({}), &map);
        assert_eq!(data["thing1"]["value"], json!("标题"));
        assert_eq!(data["thing2"]["value"], json!("正文内容"));

        let long = "字".repeat(50);
        let data = build_subscribe_data(&long, "", &json!({}), &map);
        assert_eq!(data["thing1"]["value"].as_str().unwrap().chars().count(), 20);

        // variables 中的同名标量优先于标题/正文。
        let data = build_subscribe_data("标题", "正文", &json!({"title": "变量标题"}), &map);
        assert_eq!(data["thing1"]["value"], json!("变量标题"));
    }

    #[test]
    fn subscribe_data_passes_through_wechat_data_shape() {
        let map = parse_field_map(None);
        let variables = json!({"thing1": {"value": "x"}, "time2": {"value": "2026-12-10"}});
        let data = build_subscribe_data("标题", "正文", &variables, &map);
        assert_eq!(data, variables);
    }

    #[test]
    fn failure_result_is_structured() {
        let result = ProviderSendResult::failure(
            false,
            "x",
            "y",
            Some(400),
            "req".into(),
            "resp".into(),
            12,
        );
        assert!(!result.success);
        assert_eq!(result.error_code, "x");
        assert_eq!(result.duration_ms, 12);
    }
}
