use crate::shared::errors::{AppError, AppResult};
use crate::shared::storage::config::{StorageConfig, StorageSnapshot};
use crate::shared::storage::signing::{self, CompletePart, UploadedPart};
use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::Client;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct ObjectHead {
    pub size: u64,
    pub etag: Option<String>,
    pub content_type: Option<String>,
}

pub struct StorageProvider {
    pub config: StorageConfig,
    client: Client,
}

impl StorageProvider {
    pub fn new(config: StorageConfig) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            config,
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|error| {
                    AppError::internal(format!("存储 HTTP 客户端初始化失败: {error}"))
                })?,
        })
    }

    pub fn presign_put(
        &self,
        key: &str,
        mime: &str,
        size: u64,
    ) -> AppResult<signing::SignedUpload> {
        signing::presign(&self.config, "PUT", key, "", Some(mime), Some(size))
    }

    pub fn presign_part(
        &self,
        key: &str,
        upload_id: &str,
        part: u32,
    ) -> AppResult<signing::SignedUpload> {
        let query = format!(
            "?partNumber={part}&uploadId={}",
            url::form_urlencoded::byte_serialize(upload_id.as_bytes()).collect::<String>()
        );
        signing::presign(
            &self.config,
            "PUT",
            key,
            &query,
            Some("application/octet-stream"),
            None,
        )
    }

    pub fn presign_get(&self, key: &str, mime: &str) -> AppResult<signing::SignedUpload> {
        signing::presign(&self.config, "GET", key, "", Some(mime), None)
    }

    pub fn presign_download(
        &self,
        key: &str,
        mime: &str,
        name: &str,
    ) -> AppResult<signing::SignedUpload> {
        let fallback = name
            .chars()
            .map(|value| {
                if value.is_ascii_alphanumeric() || matches!(value, '-' | '_' | '.') {
                    value
                } else {
                    '_'
                }
            })
            .take(120)
            .collect::<String>();
        let encoded =
            percent_encoding::utf8_percent_encode(name, &percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        let disposition =
            format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}");
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("response-content-disposition", &disposition);
        signing::presign(
            &self.config,
            "GET",
            key,
            &format!("?{}", query.finish()),
            Some(mime),
            None,
        )
    }

    /// 服务端直传：站点自己把一段二进制写进桶（base64 上行的抓拍图走这里），
    /// 客户端不需要 OSS 凭证，也不用先拿签名地址再回传。
    #[allow(dead_code)] // 框架公共 API：服务端直传小文件
    pub async fn put_bytes(&self, key: &str, mime: &str, bytes: &[u8]) -> AppResult<()> {
        let signed = self.presign_put(key, mime, bytes.len() as u64)?;
        let mut request = self.client.request(
            reqwest::Method::from_bytes(signed.method.as_bytes())
                .map_err(|_| AppError::internal("签名上传方法无效"))?,
            &signed.url,
        );
        for (name, value) in &signed.headers {
            request = request.header(name, value);
        }
        let response = request
            .body(bytes.to_vec())
            .send()
            .await
            .map_err(|error| AppError::internal(format!("抓拍图上传失败: {error}")))?;
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(AppError::internal(format!(
                "抓拍图上传被拒绝({status}): {}",
                body.chars().take(200).collect::<String>()
            )));
        }
        Ok(())
    }

    pub async fn initiate(&self, key: &str, mime: &str) -> AppResult<String> {
        let request = signing::control(
            &self.config,
            "POST",
            key,
            "?uploads=",
            BTreeMap::from([("content-type".into(), mime.into())]),
            vec![],
        )?;
        let response = signing::send(&self.client, request).await?;
        parse_xml_text(&read_response_text(response).await?, "UploadId")
    }

    pub async fn complete(
        &self,
        key: &str,
        upload_id: &str,
        parts: &[CompletePart],
    ) -> AppResult<()> {
        let mut parts = parts.to_vec();
        parts.sort_by_key(|part| part.part_number);
        let mut xml = String::from("<CompleteMultipartUpload>");
        for part in parts {
            xml.push_str(&format!(
                "<Part><PartNumber>{}</PartNumber><ETag>{}</ETag></Part>",
                part.part_number,
                escape_xml(&part.etag)
            ));
        }
        xml.push_str("</CompleteMultipartUpload>");
        let query = format!(
            "?uploadId={}",
            url::form_urlencoded::byte_serialize(upload_id.as_bytes()).collect::<String>()
        );
        let request = signing::control(
            &self.config,
            "POST",
            key,
            &query,
            BTreeMap::from([("content-type".into(), "application/xml".into())]),
            xml.into_bytes(),
        )?;
        let xml = read_response_text(signing::send(&self.client, request).await?).await?;
        ensure_complete_success(&xml)
    }

    pub async fn abort(&self, key: &str, upload_id: &str) -> AppResult<()> {
        let query = format!(
            "?uploadId={}",
            url::form_urlencoded::byte_serialize(upload_id.as_bytes()).collect::<String>()
        );
        match signing::send(
            &self.client,
            signing::control(&self.config, "DELETE", key, &query, BTreeMap::new(), vec![])?,
        )
        .await
        {
            Ok(_) | Err(AppError::NotFound(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub async fn list_parts(&self, key: &str, upload_id: &str) -> AppResult<Vec<UploadedPart>> {
        let upload_query =
            url::form_urlencoded::byte_serialize(upload_id.as_bytes()).collect::<String>();
        let mut result = Vec::new();
        let mut marker = None;
        loop {
            let mut query = format!("?uploadId={upload_query}&max-parts=1000");
            if let Some(marker) = marker {
                query.push_str(&format!("&part-number-marker={marker}"));
            }
            let response = signing::send(
                &self.client,
                signing::control(&self.config, "GET", key, &query, BTreeMap::new(), vec![])?,
            )
            .await?;
            let xml = read_response_text(response).await?;
            let page = parse_parts(&xml)?;
            result.extend(page);
            marker = parse_xml_text(&xml, "NextPartNumberMarker")
                .ok()
                .or_else(|| parse_xml_text(&xml, "NextMarker").ok());
            if marker
                .as_deref()
                .is_none_or(|value| value.is_empty() || value == "0")
            {
                break;
            }
            if result.len() > 10_000 {
                return Err(AppError::Validation("云端分片数量异常".into()));
            }
        }
        result.sort_by_key(|part| part.part_number);
        Ok(result)
    }

    pub async fn head(&self, key: &str) -> AppResult<ObjectHead> {
        self.head_snapshot(key, &self.config.snapshot()).await
    }

    pub async fn head_snapshot(
        &self,
        key: &str,
        snapshot: &StorageSnapshot,
    ) -> AppResult<ObjectHead> {
        let response = signing::send(
            &self.client,
            signing::control_snapshot(
                &self.config,
                snapshot,
                "HEAD",
                key,
                "",
                BTreeMap::new(),
                vec![],
            )?,
        )
        .await?;
        Ok(ObjectHead {
            size: response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok())
                .unwrap_or_default(),
            etag: response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(|value| value.trim_matches('"').to_string()),
            content_type: response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .map(str::to_string),
        })
    }

    pub async fn delete_snapshot(&self, key: &str, snapshot: &StorageSnapshot) -> AppResult<()> {
        signing::send(
            &self.client,
            signing::control_snapshot(
                &self.config,
                snapshot,
                "DELETE",
                key,
                "",
                BTreeMap::new(),
                vec![],
            )?,
        )
        .await?;
        Ok(())
    }

    pub async fn test_connection(&self) -> AppResult<()> {
        let key = format!("connection-test/{}", uuid::Uuid::new_v4());
        let upload = self.presign_put(&key, "text/plain", 2)?;
        let test_result = async {
            let mut builder = self.client.put(&upload.url).body("ok");
            for (name, value) in &upload.headers {
                if name != "host" {
                    builder = builder.header(name, value);
                }
            }
            let response = builder
                .send()
                .await
                .map_err(|error| AppError::Validation(format!("存储连接测试上传失败: {error}")))?;
            if !response.status().is_success() {
                return Err(AppError::Validation(format!(
                    "存储连接测试上传失败: HTTP {}",
                    response.status()
                )));
            }
            let head = self.head(&key).await?;
            if head.size != 2 {
                return Err(AppError::Validation("存储连接测试对象大小不一致".into()));
            }
            Ok(())
        }
        .await;
        let cleanup = self.delete_snapshot(&key, &self.config.snapshot()).await;
        test_result?;
        cleanup
    }
}

fn ensure_complete_success(xml: &str) -> AppResult<()> {
    if xml.contains("<Error>") || xml.contains("<Error ") {
        return Err(AppError::Validation(format!(
            "存储服务完成分片失败: {}",
            xml.chars().take(500).collect::<String>()
        )));
    }
    Ok(())
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn read_response_text(response: reqwest::Response) -> AppResult<String> {
    response
        .text()
        .await
        .map_err(|error| AppError::internal(format!("读取存储响应失败: {error}")))
}

fn parse_xml_text(xml: &str, name: &str) -> AppResult<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut in_target = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) if event.name().as_ref() == name.as_bytes() => in_target = true,
            Ok(Event::Text(text)) if in_target => {
                return Ok(text
                    .xml_content()
                    .map_err(|error| AppError::Validation(format!("存储响应 XML 无效: {error}")))?
                    .into_owned())
            }
            Ok(Event::End(event)) if event.name().as_ref() == name.as_bytes() => break,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => return Err(AppError::Validation(format!("存储响应 XML 无效: {error}"))),
        }
    }
    Err(AppError::Validation(format!("存储响应缺少 {name}")))
}

fn parse_parts(xml: &str) -> AppResult<Vec<UploadedPart>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut result = Vec::new();
    let mut number = None;
    let mut etag = None;
    let mut size = None;
    let mut field = String::new();
    loop {
        match reader
            .read_event()
            .map_err(|error| AppError::Validation(format!("存储响应 XML 无效: {error}")))?
        {
            Event::Start(event) => {
                field = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if field == "Part" {
                    number = None;
                    etag = None;
                    size = None;
                }
            }
            Event::Text(text) => {
                let value = text
                    .xml_content()
                    .map_err(|error| AppError::Validation(format!("存储响应 XML 无效: {error}")))?
                    .into_owned();
                match field.as_str() {
                    "PartNumber" => number = value.parse().ok(),
                    "ETag" => etag = Some(value.trim_matches('"').to_string()),
                    "Size" => size = value.parse().ok(),
                    _ => {}
                }
            }
            Event::End(event) if event.name().as_ref() == b"Part" => {
                if let (Some(part_number), Some(etag), Some(size)) = (number, etag.take(), size) {
                    result.push(UploadedPart {
                        part_number,
                        etag,
                        size,
                    });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_completion_error_xml() {
        assert!(ensure_complete_success("<Error><Code>InvalidPart</Code></Error>").is_err());
        assert!(ensure_complete_success(
            "<CompleteMultipartUploadResult></CompleteMultipartUploadResult>"
        )
        .is_ok());
    }

    #[test]
    fn download_presign_forces_attachment_and_preserves_unicode_name() {
        let mut config = StorageConfig::default();
        config.enabled = true;
        config.providers.minio.endpoint = "https://minio.example.com".into();
        config.providers.minio.bucket = "private".into();
        config.providers.minio.region = "us-east-1".into();
        config.providers.minio.path_style = true;
        config.providers.minio.access_key = "AKID".into();
        config.providers.minio.secret_key = "secret".into();
        let provider = StorageProvider::new(config).unwrap();
        let signed = provider
            .presign_download("sample.txt", "text/plain", "报告 1.txt")
            .unwrap();
        let url = url::Url::parse(&signed.url).unwrap();
        let disposition = url
            .query_pairs()
            .find(|(key, _)| key == "response-content-disposition")
            .map(|(_, value)| value.into_owned())
            .unwrap();
        assert!(disposition.starts_with("attachment;"));
        assert!(disposition.contains("filename*=UTF-8''"));
        assert!(disposition.contains("%E6%8A%A5%E5%91%8A"));
    }

    #[test]
    fn parses_multipart_parts_from_all_providers() {
        let xml = r#"<ListPartsResult><Part><PartNumber>1</PartNumber><ETag>"abc"</ETag><Size>1024</Size></Part><Part><PartNumber>2</PartNumber><ETag>def</ETag><Size>2048</Size></Part></ListPartsResult>"#;
        let parts = parse_parts(xml).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].etag, "abc");
        assert_eq!(parts[1].size, 2048);
    }
}
