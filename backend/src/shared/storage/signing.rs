use crate::shared::errors::{AppError, AppResult};
use crate::shared::storage::config::{ProviderKind, StorageConfig, StorageSnapshot};
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use url::Url;
use utoipa::ToSchema;

pub const SIGNED_URL_TTL_SECONDS: i64 = 900;

type HmacSha256 = Hmac<Sha256>;
type HmacSha1 = Hmac<Sha1>;

#[derive(Debug, Clone)]
pub struct SignedRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignedUpload {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompletePart {
    pub part_number: u32,
    pub etag: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadedPart {
    pub part_number: u32,
    pub etag: String,
    pub size: u64,
}

fn encode(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC)
        .to_string()
        .replace("%2D", "-")
        .replace("%2E", ".")
        .replace("%5F", "_")
        .replace("%7E", "~")
        .replace('*', "%2A")
}

fn hmac_sha256(key: &[u8], value: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC 接受任意密钥");
    mac.update(value.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hmac_sha1_hex(key: &[u8], value: &str) -> String {
    let mut mac = HmacSha1::new_from_slice(key).expect("HMAC 接受任意密钥");
    mac.update(value.as_bytes());
    hex(&mac.finalize().into_bytes())
}

fn hex(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn now() -> chrono::DateTime<chrono::Utc> {
    Utc::now()
}

fn amz_date(time: &chrono::DateTime<chrono::Utc>) -> String {
    time.format("%Y%m%dT%H%M%SZ").to_string()
}

fn short_date(time: &chrono::DateTime<chrono::Utc>) -> String {
    time.format("%Y%m%d").to_string()
}

fn normalize_endpoint(endpoint: &str) -> AppResult<String> {
    let endpoint = endpoint.trim().trim_end_matches('/');
    // 与 OSS/COS 保持一致：未写协议时按 https 补全，避免同一份配置在保存与签名阶段校验口径不同。
    if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
        Ok(endpoint.to_string())
    } else if endpoint.is_empty() {
        Err(AppError::Validation("MinIO endpoint 不能为空".into()))
    } else {
        Ok(format!("https://{endpoint}"))
    }
}

fn object_url(config: &StorageConfig, object_key: &str, query: &str) -> AppResult<Url> {
    let snapshot = config.snapshot();
    object_url_for_snapshot(&snapshot, object_key, query)
}

fn object_url_for_snapshot(
    snapshot: &StorageSnapshot,
    object_key: &str,
    query: &str,
) -> AppResult<Url> {
    let endpoint = snapshot.endpoint.trim();
    let endpoint = if endpoint.is_empty() {
        match snapshot.provider {
            ProviderKind::Oss => format!("https://oss-{}.aliyuncs.com", snapshot.region),
            ProviderKind::Cos => format!("https://cos.{}.myqcloud.com", snapshot.region),
            ProviderKind::Minio => {
                return Err(AppError::Validation("MinIO endpoint 不能为空".into()))
            }
        }
    } else if matches!(snapshot.provider, ProviderKind::Minio) || endpoint.contains("://") {
        normalize_endpoint(endpoint)?
    } else {
        format!("https://{endpoint}")
    };
    let mut url = Url::parse(&endpoint)
        .map_err(|error| AppError::Validation(format!("endpoint 无效: {error}")))?;
    let host = url
        .host_str()
        .ok_or_else(|| AppError::Validation("endpoint 缺少主机名".into()))?
        .to_string();
    let path_style = (matches!(snapshot.provider, ProviderKind::Minio) && snapshot.path_style)
        || host.parse::<std::net::IpAddr>().is_ok();
    if !path_style && host != snapshot.bucket && !host.starts_with(&format!("{}.", snapshot.bucket))
    {
        url.set_host(Some(&format!("{}.{host}", snapshot.bucket)))
            .map_err(|error| AppError::Validation(format!("存储桶地址无效: {error}")))?;
    }
    if path_style {
        let prefix = url.path().trim_end_matches('/');
        url.set_path(&format!("{prefix}/{}/{object_key}", snapshot.bucket));
    } else {
        url.set_path(&format!("/{object_key}"));
    }
    let query = query.trim_start_matches('?');
    url.set_query((!query.is_empty()).then_some(query));
    Ok(url)
}

fn authority(url: &Url) -> String {
    url[url::Position::BeforeHost..url::Position::AfterPort].to_string()
}

fn canonical_uri(url: &Url) -> String {
    // Url 已对非 ASCII 与保留字符编码；对象名中的 % 需保持双引号规则。
    url.path().to_string()
}

/// OSS V4 的 CanonicalURI 是带 Bucket 的资源路径（`/{bucket}/{object}`），
/// 与 URL 是否把 Bucket 放在主机名里无关；缺 Bucket 会直接 SignatureDoesNotMatch。
fn oss_canonical_uri(url: &Url, bucket: &str) -> String {
    let path = url.path();
    let prefix = format!("/{bucket}/");
    if path.starts_with(&prefix) || path == format!("/{bucket}") {
        path.to_string()
    } else {
        format!("/{bucket}{path}")
    }
}

fn cos_canonical_uri(url: &Url) -> String {
    // COS 的 CanonicalUri 使用解码后的 UTF-8 路径，签名前不再进行 URL 编码。
    percent_encoding::percent_decode_str(url.path())
        .decode_utf8_lossy()
        .into_owned()
}

fn canonical_query(url: &Url) -> String {
    let mut values = url
        .query_pairs()
        .map(|(key, value)| (encode(&key), encode(&value)))
        .collect::<Vec<_>>();
    values.sort();
    values
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// OSS 的 CanonicalQueryString 对空值参数只保留参数名（`?uploads` 记为 `uploads`，
/// 而不是 `uploads=`），带等号会导致 SignatureDoesNotMatch。
fn oss_canonical_query(url: &Url) -> String {
    let mut values = url
        .query_pairs()
        .map(|(key, value)| {
            if value.is_empty() {
                encode(&key)
            } else {
                format!("{}={}", encode(&key), encode(&value))
            }
        })
        .collect::<Vec<_>>();
    values.sort();
    values.join("&")
}

fn cos_query(url: &Url) -> String {
    let mut values = url
        .query_pairs()
        .map(|(key, value)| (encode(&key).to_ascii_lowercase(), encode(&value)))
        .collect::<Vec<_>>();
    values.sort();
    values
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn cos_headers(headers: &BTreeMap<String, String>, names: &str) -> String {
    names
        .split(';')
        .filter(|name| !name.is_empty())
        .map(|name| {
            let value = headers.get(name).cloned().unwrap_or_default();
            format!("{name}={}", encode(value.trim()))
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn signed_headers(headers: &BTreeMap<String, String>, required: &[&str]) -> String {
    let mut names = headers.keys().cloned().collect::<Vec<_>>();
    for name in required {
        if !names.iter().any(|item| item == name) {
            names.push((*name).to_string());
        }
    }
    names.sort();
    names.dedup();
    names.join(";")
}

fn canonical_headers(url: &Url, headers: &BTreeMap<String, String>, names: &str) -> String {
    let host = authority(url);
    let mut result = String::new();
    for name in names.split(';') {
        let value = if name == "host" {
            host.clone()
        } else {
            headers.get(name).cloned().unwrap_or_default()
        };
        result.push_str(name);
        result.push(':');
        result.push_str(
            value
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .as_str(),
        );
        result.push('\n');
    }
    result
}

fn payload_hash(body: &[u8]) -> String {
    hex(&Sha256::digest(body))
}

fn s3_scope(config: &StorageConfig, time: &chrono::DateTime<chrono::Utc>) -> String {
    format!(
        "{}/{}/s3/aws4_request",
        short_date(time),
        config.snapshot().region
    )
}

fn s3_sign_at(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: &mut BTreeMap<String, String>,
    body: &[u8],
    time: &chrono::DateTime<chrono::Utc>,
    presign: bool,
    ttl: i64,
) -> AppResult<SignedRequest> {
    let snapshot = config.snapshot();
    let (access_key, secret_key) = config.credentials();
    headers.insert("host".into(), authority(url));
    if presign {
        // 预签名的时间在查询参数中，不能同时作为 SignedHeaders 中的 x-amz-date。
        headers.remove("x-amz-date");
    } else {
        headers.insert("x-amz-date".into(), amz_date(time));
        headers.insert("x-amz-content-sha256".into(), payload_hash(body));
    }
    let names = signed_headers(headers, &["host"]);
    let hash = if presign {
        "UNSIGNED-PAYLOAD".to_string()
    } else {
        payload_hash(body)
    };
    let scope = s3_scope(config, time);
    let mut final_url = url.clone();
    if presign {
        final_url
            .query_pairs_mut()
            .append_pair("X-Amz-Algorithm", "AWS4-HMAC-SHA256")
            .append_pair("X-Amz-Credential", &format!("{access_key}/{scope}"))
            .append_pair("X-Amz-Date", &amz_date(time))
            .append_pair("X-Amz-Expires", &ttl.to_string())
            .append_pair("X-Amz-SignedHeaders", &names);
    }
    let canonical = format!(
        "{method}\n{}\n{}\n{}\n{names}\n{hash}",
        canonical_uri(&final_url),
        canonical_query(&final_url),
        canonical_headers(&final_url, headers, &names)
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        amz_date(time),
        hex(&Sha256::digest(canonical.as_bytes()))
    );
    let date_key = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), &short_date(time));
    let region_key = hmac_sha256(&date_key, &snapshot.region);
    let service_key = hmac_sha256(&region_key, "s3");
    let signing_key = hmac_sha256(&service_key, "aws4_request");
    let signature = hex(&hmac_sha256(&signing_key, &string_to_sign));
    let authorization = format!("AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={names}, Signature={signature}");
    if presign {
        final_url
            .query_pairs_mut()
            .append_pair("X-Amz-Signature", &signature);
    } else {
        headers.insert("authorization".into(), authorization);
    }
    Ok(SignedRequest {
        method: method.into(),
        url: final_url.to_string(),
        headers: headers.clone(),
        body: body.to_vec(),
    })
}

fn s3_sign(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: &mut BTreeMap<String, String>,
    body: &[u8],
    time: &chrono::DateTime<chrono::Utc>,
    presign: bool,
) -> AppResult<SignedRequest> {
    s3_sign_at(
        config,
        method,
        url,
        headers,
        body,
        time,
        presign,
        SIGNED_URL_TTL_SECONDS,
    )
}

fn oss_mandatory_headers(headers: &BTreeMap<String, String>) -> Vec<String> {
    headers
        .keys()
        .filter(|name| {
            matches!(name.as_str(), "content-type" | "content-md5") || name.starts_with("x-oss-")
        })
        .cloned()
        .collect()
}

fn oss_sign_at(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: &mut BTreeMap<String, String>,
    body: &[u8],
    time: &chrono::DateTime<chrono::Utc>,
    presign: bool,
) -> AppResult<SignedRequest> {
    let snapshot = config.snapshot();
    let (access_key, secret_key) = config.credentials();
    headers.insert("host".into(), authority(url));
    let scope = format!(
        "{}/{}/oss/aliyun_v4_request",
        short_date(time),
        snapshot.region
    );
    let mut final_url = url.clone();
    let (mut canonical_names, additional) = if presign {
        // URL 模式的 x-oss-date 在查询参数中，x-oss-content-sha256 不参与签名。
        headers.remove("x-oss-date");
        headers.remove("x-oss-content-sha256");
        let mut additional = headers
            .keys()
            .filter(|name| {
                !matches!(
                    name.as_str(),
                    "content-type" | "content-md5" | "authorization"
                ) && !name.starts_with("x-oss-")
            })
            .cloned()
            .collect::<Vec<_>>();
        additional.push("host".into());
        additional.sort();
        additional.dedup();
        final_url
            .query_pairs_mut()
            .append_pair("x-oss-signature-version", "OSS4-HMAC-SHA256")
            .append_pair("x-oss-expires", &SIGNED_URL_TTL_SECONDS.to_string())
            .append_pair("x-oss-credential", &format!("{access_key}/{scope}"))
            .append_pair("x-oss-date", &amz_date(time))
            .append_pair("x-oss-additional-headers", &additional.join(";"));
        let mut names = oss_mandatory_headers(headers);
        names.extend(additional.iter().cloned());
        (names, additional.join(";"))
    } else {
        headers.insert("x-oss-date".into(), amz_date(time));
        headers.insert("x-oss-content-sha256".into(), "UNSIGNED-PAYLOAD".into());
        let mut additional = headers
            .keys()
            .filter(|name| {
                !matches!(
                    name.as_str(),
                    "host" | "authorization" | "content-type" | "content-md5"
                ) && !name.starts_with("x-oss-")
            })
            .cloned()
            .collect::<Vec<_>>();
        // 有无额外签名头都要能通过 OSS 的授权信息校验：AdditionalHeaders 为空会被
        // 拒绝（InvalidArgument: Authorization header value is empty），此时补上 host。
        if additional.is_empty() {
            additional.push("host".into());
        }
        additional.sort();
        additional.dedup();
        let mut names = oss_mandatory_headers(headers);
        names.extend(additional.iter().cloned());
        (names, additional.join(";"))
    };
    canonical_names.sort();
    canonical_names.dedup();
    let names = canonical_names.join(";");
    let canonical = format!(
        "{method}\n{}\n{}\n{}\n{additional}\nUNSIGNED-PAYLOAD",
        oss_canonical_uri(&final_url, &snapshot.bucket),
        oss_canonical_query(&final_url),
        canonical_headers(&final_url, headers, &names)
    );
    let canonical_hash = hex(&Sha256::digest(canonical.as_bytes()));
    let string_to_sign = format!(
        "OSS4-HMAC-SHA256\n{}\n{scope}\n{canonical_hash}",
        amz_date(time)
    );
    let date_key = hmac_sha256(
        format!("aliyun_v4{secret_key}").as_bytes(),
        &short_date(time),
    );
    let region_key = hmac_sha256(&date_key, &snapshot.region);
    let service_key = hmac_sha256(&region_key, "oss");
    let signing_key = hmac_sha256(&service_key, "aliyun_v4_request");
    let signature = hex(&hmac_sha256(&signing_key, &string_to_sign));
    if presign {
        final_url
            .query_pairs_mut()
            .append_pair("x-oss-signature", &signature);
    } else {
        headers.insert("authorization".into(), format!("OSS4-HMAC-SHA256 Credential={access_key}/{scope}, AdditionalHeaders={additional}, Signature={signature}"));
    }
    Ok(SignedRequest {
        method: method.into(),
        url: final_url.to_string(),
        headers: headers.clone(),
        body: body.to_vec(),
    })
}

fn oss_sign(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: &mut BTreeMap<String, String>,
    body: &[u8],
    time: &chrono::DateTime<chrono::Utc>,
    presign: bool,
) -> AppResult<SignedRequest> {
    oss_sign_at(config, method, url, headers, body, time, presign)
}

fn cos_sign_at(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: &mut BTreeMap<String, String>,
    body: &[u8],
    time: &chrono::DateTime<chrono::Utc>,
    presign: bool,
    ttl: i64,
) -> AppResult<SignedRequest> {
    let (secret_id, secret_key) = config.credentials();
    let start = time.timestamp();
    let key_time = format!("{start};{}", start + ttl);
    headers.insert("host".into(), authority(url));
    let names = signed_headers(headers, &["host"]).to_ascii_lowercase();
    let url_param_list = {
        let mut names = url
            .query_pairs()
            .map(|(key, _)| encode(&key).to_ascii_lowercase())
            .collect::<Vec<_>>();
        names.sort();
        names.dedup();
        names.join(";")
    };
    let sign_key = hmac_sha1_hex(secret_key.as_bytes(), &key_time);
    let canonical = format!(
        "{}\n{}\n{}\n{}\n",
        method.to_ascii_lowercase(),
        cos_canonical_uri(url),
        cos_query(url),
        cos_headers(headers, &names)
    );
    let canonical_hash = hex(&Sha1::digest(canonical.as_bytes()));
    let string_to_sign = format!("sha1\n{key_time}\n{canonical_hash}\n");
    let signature = hmac_sha1_hex(sign_key.as_bytes(), &string_to_sign);
    let mut final_url = url.clone();
    let query = [
        ("q-sign-algorithm", "sha1"),
        ("q-ak", secret_id),
        ("q-sign-time", &key_time),
        ("q-key-time", &key_time),
        ("q-header-list", &names),
        ("q-url-param-list", &url_param_list),
        ("q-signature", &signature),
    ];
    if presign {
        for (key, value) in query {
            final_url.query_pairs_mut().append_pair(key, value);
        }
    } else {
        headers.insert(
            "authorization".into(),
            query
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join("&"),
        );
        headers.insert("x-cos-date".into(), amz_date(time));
    }
    Ok(SignedRequest {
        method: method.into(),
        url: final_url.to_string(),
        headers: headers.clone(),
        body: body.to_vec(),
    })
}

fn cos_sign(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: &mut BTreeMap<String, String>,
    body: &[u8],
    time: &chrono::DateTime<chrono::Utc>,
    presign: bool,
) -> AppResult<SignedRequest> {
    cos_sign_at(
        config,
        method,
        url,
        headers,
        body,
        time,
        presign,
        SIGNED_URL_TTL_SECONDS,
    )
}

pub fn sign(
    config: &StorageConfig,
    method: &str,
    url: &Url,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
    presign: bool,
) -> AppResult<SignedRequest> {
    let mut headers = headers
        .into_iter()
        .map(|(key, value)| (key.to_ascii_lowercase(), value))
        .collect::<BTreeMap<_, _>>();
    let time = now();
    match config.provider {
        ProviderKind::Minio => s3_sign(config, method, url, &mut headers, &body, &time, presign),
        ProviderKind::Oss => oss_sign(config, method, url, &mut headers, &body, &time, presign),
        ProviderKind::Cos => cos_sign(config, method, url, &mut headers, &body, &time, presign),
    }
}

pub fn presign(
    config: &StorageConfig,
    method: &str,
    object_key: &str,
    query: &str,
    content_type: Option<&str>,
    content_length: Option<u64>,
) -> AppResult<SignedUpload> {
    let mut headers = BTreeMap::new();
    // GET 由浏览器直接打开，不会发送 Content-Type；仅上传请求绑定该头。
    if method.eq_ignore_ascii_case("PUT") {
        if let Some(content_type) = content_type {
            headers.insert("content-type".into(), content_type.into());
        }
    }
    if matches!(config.provider, ProviderKind::Oss) && method == "PUT" {
        headers.insert("x-oss-forbid-overwrite".into(), "false".into());
    }
    // 长度通过签名 URL 无法在所有云厂商可靠绑定；服务端在完成时使用 HEAD 精确校验。
    let _ = content_length;
    let signed = sign(
        config,
        method,
        &object_url(config, object_key, query)?,
        headers,
        vec![],
        true,
    )?;
    Ok(SignedUpload {
        url: signed.url,
        method: signed.method,
        // Host 由浏览器根据 URL 自动发送，不能作为可设置的请求头返回。
        headers: signed
            .headers
            .into_iter()
            .filter(|(name, _)| name != "host")
            .collect(),
        expires_at: now() + chrono::Duration::seconds(SIGNED_URL_TTL_SECONDS),
    })
}

pub async fn send(
    client: &reqwest::Client,
    request: SignedRequest,
) -> AppResult<reqwest::Response> {
    let method = reqwest::Method::from_bytes(request.method.as_bytes())
        .map_err(|error| AppError::internal(format!("存储请求方法无效: {error}")))?;
    let mut builder = client.request(method, &request.url);
    for (key, value) in request.headers {
        builder = builder.header(key, value);
    }
    let response = builder
        .body(request.body)
        .send()
        .await
        .map_err(|error| AppError::internal(format!("存储服务请求失败: {error}")))?;
    if !response.status().is_success() {
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(AppError::NotFound("存储对象或上传会话不存在".into()));
        }
        let body = response.text().await.unwrap_or_default();
        return Err(AppError::Validation(format!(
            "存储服务拒绝请求（HTTP {status}）: {}",
            body.chars().take(500).collect::<String>()
        )));
    }
    Ok(response)
}

pub fn control(
    config: &StorageConfig,
    method: &str,
    object_key: &str,
    query: &str,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
) -> AppResult<SignedRequest> {
    sign(
        config,
        method,
        &object_url(config, object_key, query)?,
        headers,
        body,
        false,
    )
}

pub fn control_snapshot(
    config: &StorageConfig,
    snapshot: &StorageSnapshot,
    method: &str,
    object_key: &str,
    query: &str,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
) -> AppResult<SignedRequest> {
    let config = config.with_snapshot(snapshot)?;
    let url = object_url_for_snapshot(&config.snapshot(), object_key, query)?;
    sign(&config, method, &url, headers, body, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_protects_object_names() {
        assert_eq!(encode("目录/a b+c%"), "%E7%9B%AE%E5%BD%95%2Fa%20b%2Bc%25");
        assert_eq!(encode("AZaz09-._~*"), "AZaz09-._~%2A");
    }

    #[test]
    fn oss_canonical_request_follows_server_rules() {
        let mut config = StorageConfig::default();
        config.enabled = true;
        config.provider = ProviderKind::Oss;
        config.providers.oss.endpoint = "oss-cn-chengdu.aliyuncs.com".into();
        config.providers.oss.bucket = "sslioss-erp".into();
        config.providers.oss.region = "cn-chengdu".into();
        config.providers.oss.access_key_id = "AK".into();
        config.providers.oss.access_key_secret = "SK".into();

        let url = object_url(&config, "files/1/文件.txt", "?uploads=").unwrap();
        // 虚拟主机风格：URL 路径不含 Bucket，但 CanonicalURI 必须补上。
        assert_eq!(url.path(), "/files/1/%E6%96%87%E4%BB%B6.txt");
        assert_eq!(
            oss_canonical_uri(&url, "sslioss-erp"),
            "/sslioss-erp/files/1/%E6%96%87%E4%BB%B6.txt"
        );
        // 空值参数只保留参数名，不能写成 uploads=。
        assert_eq!(oss_canonical_query(&url), "uploads");

        let signed = sign(
            &config,
            "POST",
            &url,
            BTreeMap::from([("content-type".into(), "application/octet-stream".into())]),
            vec![],
            false,
        )
        .unwrap();
        // 无额外签名头时 AdditionalHeaders 会被 OSS 判为空值拒绝，故补上 host。
        assert!(signed.headers["authorization"].contains("AdditionalHeaders=host,"));
    }

    #[test]
    fn get_presign_does_not_bind_content_type() {
        let mut config = StorageConfig::default();
        config.providers.minio.endpoint = "https://minio.example.com".into();
        config.providers.minio.bucket = "private".into();
        config.providers.minio.region = "us-east-1".into();
        config.providers.minio.path_style = true;
        config.providers.minio.access_key = "AKID".into();
        config.providers.minio.secret_key = "secret".into();
        let signed =
            presign(&config, "GET", "file.txt", "", Some("text/plain"), None).expect("GET presign");
        assert!(!signed.headers.contains_key("content-type"));
    }

    #[test]
    fn s3_signature_binds_method_object_and_headers() {
        let mut config = StorageConfig::default();
        config.providers.minio = crate::shared::storage::config::MinioConfig {
            endpoint: "https://minio.example.com".into(),
            bucket: "private".into(),
            region: "us-east-1".into(),
            path_style: true,
            access_key: "AKID".into(),
            secret_key: "secret".into(),
        };
        let url = object_url(&config, "files/1/文件.txt", "").unwrap();
        let first = sign(
            &config,
            "PUT",
            &url,
            BTreeMap::from([("content-type".into(), "text/plain".into())]),
            b"hello".to_vec(),
            false,
        )
        .unwrap();
        let second = sign(
            &config,
            "PUT",
            &object_url(&config, "files/1/other.txt", "").unwrap(),
            BTreeMap::from([("content-type".into(), "text/plain".into())]),
            b"hello".to_vec(),
            false,
        )
        .unwrap();
        assert_ne!(
            first.headers["authorization"],
            second.headers["authorization"]
        );
        assert!(first.url.contains("%E6%96%87%E4%BB%B6.txt"));
    }

    fn query_value(url: &str, name: &str) -> String {
        Url::parse(url)
            .unwrap()
            .query_pairs()
            .find(|(key, _)| key == name)
            .unwrap()
            .1
            .to_string()
    }

    #[test]
    fn s3_matches_aws_presigned_url_vector() {
        let mut config = StorageConfig::default();
        config.providers.minio = crate::shared::storage::config::MinioConfig {
            endpoint: "https://examplebucket.s3.amazonaws.com".into(),
            bucket: "examplebucket".into(),
            region: "us-east-1".into(),
            path_style: false,
            access_key: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
        };
        let time = chrono::DateTime::parse_from_rfc3339("2013-05-24T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let signed = s3_sign_at(
            &config,
            "GET",
            &object_url(&config, "test.txt", "").unwrap(),
            &mut BTreeMap::new(),
            &[],
            &time,
            true,
            86400,
        )
        .unwrap();
        assert_eq!(query_value(&signed.url, "X-Amz-SignedHeaders"), "host");
        assert_eq!(
            query_value(&signed.url, "X-Amz-Signature"),
            "aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"
        );
    }

    #[test]
    fn oss_matches_official_header_vector() {
        let mut config = StorageConfig::default();
        config.provider = ProviderKind::Oss;
        config.providers.oss = crate::shared::storage::config::OssConfig {
            endpoint: "oss-cn-hangzhou.aliyuncs.com".into(),
            bucket: "examplebucket".into(),
            region: "cn-hangzhou".into(),
            access_key_id: "LTAI****************".into(),
            access_key_secret: "yourAccessKeySecret".into(),
        };
        let time = chrono::DateTime::parse_from_rfc3339("2025-04-11T06:41:24Z")
            .unwrap()
            .with_timezone(&Utc);
        let headers = BTreeMap::from([
            ("content-disposition".into(), "attachment".into()),
            ("content-length".into(), "3".into()),
            ("content-md5".into(), "ICy5YqxZB1uWSwcVLSNLcA==".into()),
            ("content-type".into(), "text/plain".into()),
        ]);
        let signed = oss_sign_at(
            &config,
            "PUT",
            &Url::parse(
                "https://examplebucket.oss-cn-hangzhou.aliyuncs.com/examplebucket/exampleobject",
            )
            .unwrap(),
            &mut headers.clone(),
            b"abc",
            &time,
            false,
        )
        .unwrap();
        // 官方文档注明 SigningKey 中间值仅供参考；按 SDK 派生公式计算得到此签名。
        assert!(signed.headers["authorization"]
            .ends_with("d3694c2dfc5371ee6acd35e88c4871ac95a7ba01d3a2f476768fe61218590097"));
        assert!(signed.headers["authorization"]
            .contains("AdditionalHeaders=content-disposition;content-length"));
    }

    #[test]
    fn cos_matches_documented_upload_vector() {
        // 沿用腾讯云 COS 官方文档的签名向量（方法、Header、时间、桶名均不变），
        // 但文档里的示例密钥已换成占位值，避免密钥扫描器把公开示例误判为真实泄露。
        // 期望签名由一份先用官方向量（3b8851a1…）自校验通过的独立实现算出。
        let mut config = StorageConfig::default();
        config.provider = ProviderKind::Cos;
        config.providers.cos = crate::shared::storage::config::CosConfig {
            endpoint: String::new(),
            bucket: "examplebucket-1250000000".into(),
            region: "ap-beijing".into(),
            secret_id: "axboot-demo-secret-id-0123456789abcdef".into(),
            secret_key: "axboot-demo-secret-key-0123456789abcdef".into(),
        };
        let time = chrono::DateTime::from_timestamp(1557989151, 0).unwrap();
        let mut headers = BTreeMap::from([
            ("content-length".into(), "13".into()),
            ("content-md5".into(), "mQ/fVh815F3k6TAUm8m0eg==".into()),
            ("content-type".into(), "text/plain".into()),
            ("date".into(), "Thu, 16 May 2019 06:45:51 GMT".into()),
            ("x-cos-acl".into(), "private".into()),
            ("x-cos-grant-read".into(), "uin=\"100000000011\"".into()),
        ]);
        let url = Url::parse(
            "https://examplebucket-1250000000.cos.ap-beijing.myqcloud.com/exampleobject(腾讯云)",
        )
        .unwrap();
        let signed = cos_sign_at(
            &config,
            "PUT",
            &url,
            &mut headers,
            b"ObjectContent",
            &time,
            false,
            7200,
        )
        .unwrap();
        assert!(
            signed.headers["authorization"].ends_with("3d1eadc31784731f29c62be520ce0a2490a505cc")
        );
        assert!(signed.headers["authorization"].contains("q-key-time=1557989151;1557996351"));
    }

    #[test]
    fn object_urls_preserve_ports_and_default_cloud_endpoints() {
        let mut snapshot = StorageConfig::default().snapshot();
        snapshot.bucket = "private".into();
        snapshot.endpoint = "http://localhost:9000".into();
        snapshot.path_style = false;
        assert_eq!(
            object_url_for_snapshot(&snapshot, "a.txt", "")
                .unwrap()
                .authority(),
            "private.localhost:9000"
        );
        snapshot.endpoint = "http://127.0.0.1:9000".into();
        snapshot.path_style = false;
        assert_eq!(
            object_url_for_snapshot(&snapshot, "a.txt", "")
                .unwrap()
                .as_str(),
            "http://127.0.0.1:9000/private/a.txt"
        );
        snapshot.provider = ProviderKind::Oss;
        snapshot.endpoint.clear();
        snapshot.region = "cn-hangzhou".into();
        assert_eq!(
            object_url_for_snapshot(&snapshot, "a.txt", "")
                .unwrap()
                .host_str(),
            Some("private.oss-cn-hangzhou.aliyuncs.com")
        );
        snapshot.provider = ProviderKind::Cos;
        snapshot.endpoint = "cos.ap-shanghai.myqcloud.com".into();
        snapshot.region = "ap-shanghai".into();
        assert_eq!(
            object_url_for_snapshot(&snapshot, "a.txt", "")
                .unwrap()
                .as_str(),
            "https://private.cos.ap-shanghai.myqcloud.com/a.txt"
        );
    }
}
