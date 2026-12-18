use crate::shared::crypto;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::settings::SettingView;
use serde::{Deserialize, Serialize};

pub const CATEGORY: &str = "storage";
pub const DEFAULT_MAX_FILE_SIZE: u64 = 5 * 1024 * 1024 * 1024;
pub const DEFAULT_MULTIPART_THRESHOLD: u64 = 20 * 1024 * 1024;
pub const DEFAULT_PART_SIZE: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Minio,
    Oss,
    Cos,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minio => "minio",
            Self::Oss => "oss",
            Self::Cos => "cos",
        }
    }

    pub fn parse(value: &str) -> AppResult<Self> {
        match value {
            "minio" => Ok(Self::Minio),
            "oss" => Ok(Self::Oss),
            "cos" => Ok(Self::Cos),
            _ => Err(AppError::Validation(
                "存储类型必须是 minio、oss 或 cos".into(),
            )),
        }
    }
}

/// S3 V4 签名必须带 region，MinIO 本身没有区域概念，未填写时按 SDK 默认值兜底。
pub const DEFAULT_MINIO_REGION: &str = "us-east-1";

fn minio_region(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        DEFAULT_MINIO_REGION.to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StorageConfig {
    pub enabled: bool,
    pub provider: ProviderKind,
    #[serde(alias = "max_file_size")]
    pub max_file_size: u64,
    #[serde(alias = "multipart_threshold")]
    pub multipart_threshold: u64,
    #[serde(alias = "part_size")]
    pub part_size: u64,
    pub providers: ProviderConfigs,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: ProviderKind::Minio,
            max_file_size: DEFAULT_MAX_FILE_SIZE,
            multipart_threshold: DEFAULT_MULTIPART_THRESHOLD,
            part_size: DEFAULT_PART_SIZE,
            providers: ProviderConfigs::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfigs {
    pub minio: MinioConfig,
    pub oss: OssConfig,
    pub cos: CosConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MinioConfig {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    #[serde(alias = "path_style")]
    pub path_style: bool,
    #[serde(alias = "access_key")]
    pub access_key: String,
    #[serde(alias = "secret_key")]
    pub secret_key: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OssConfig {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    #[serde(alias = "access_key_id")]
    pub access_key_id: String,
    #[serde(alias = "access_key_secret")]
    pub access_key_secret: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CosConfig {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    #[serde(alias = "secret_id")]
    pub secret_id: String,
    #[serde(alias = "secret_key")]
    pub secret_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSnapshot {
    pub provider: ProviderKind,
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub path_style: bool,
}

impl StorageConfig {
    pub fn from_effective(view: &SettingView, encryption_key: &str) -> AppResult<Self> {
        let value = crypto::decrypt_config(view.effective_config.clone(), encryption_key)?;
        let parsed: Self = serde_json::from_value(value)
            .map_err(|error| AppError::Validation(format!("存储配置格式无效: {error}")))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn validate(&self) -> AppResult<()> {
        if self.max_file_size == 0 || self.max_file_size > 5 * 1024 * 1024 * 1024 {
            return Err(AppError::Validation(
                "单文件大小必须在 1 字节到 5 GiB 之间".into(),
            ));
        }
        if self.multipart_threshold == 0 || self.multipart_threshold > self.max_file_size {
            return Err(AppError::Validation(
                "分片阈值必须大于 0 且不超过单文件大小上限".into(),
            ));
        }
        if !(5 * 1024 * 1024..=5 * 1024 * 1024 * 1024).contains(&self.part_size) {
            return Err(AppError::Validation(
                "分片大小必须在 5 MiB 到 5 GiB 之间".into(),
            ));
        }
        let expected_parts = self.multipart_threshold.div_ceil(self.part_size).max(2);
        if expected_parts > 10_000 || self.max_file_size.div_ceil(self.part_size) > 10_000 {
            return Err(AppError::Validation("分片数量不能超过 10000".into()));
        }
        if !self.enabled {
            return Ok(());
        }
        let (endpoint, bucket, region, key, secret) = match self.provider {
            ProviderKind::Minio => (
                &self.providers.minio.endpoint,
                &self.providers.minio.bucket,
                &self.providers.minio.region,
                &self.providers.minio.access_key,
                &self.providers.minio.secret_key,
            ),
            ProviderKind::Oss => (
                &self.providers.oss.endpoint,
                &self.providers.oss.bucket,
                &self.providers.oss.region,
                &self.providers.oss.access_key_id,
                &self.providers.oss.access_key_secret,
            ),
            ProviderKind::Cos => (
                &self.providers.cos.endpoint,
                &self.providers.cos.bucket,
                &self.providers.cos.region,
                &self.providers.cos.secret_id,
                &self.providers.cos.secret_key,
            ),
        };
        for (name, value) in [
            ("bucket", bucket),
            ("access key", key),
            ("secret key", secret),
        ] {
            if value.trim().is_empty() {
                return Err(AppError::Validation(format!(
                    "当前存储类型的 {name} 不能为空"
                )));
            }
        }
        // MinIO 没有区域概念，签名时统一按 us-east-1 兜底，这里不强制填写。
        if !matches!(self.provider, ProviderKind::Minio) && region.trim().is_empty() {
            return Err(AppError::Validation(
                "当前存储类型的 region 不能为空".into(),
            ));
        }
        if matches!(self.provider, ProviderKind::Minio) && endpoint.trim().is_empty() {
            return Err(AppError::Validation(
                "当前存储类型的 endpoint 不能为空".into(),
            ));
        }
        if !endpoint.trim().is_empty() {
            if endpoint.contains('@') {
                return Err(AppError::Validation(
                    "存储 endpoint 不能包含用户信息".into(),
                ));
            }
            let endpoint = if endpoint.contains("://") {
                endpoint.to_string()
            } else {
                format!("https://{endpoint}")
            };
            let parsed = url::Url::parse(&endpoint)
                .map_err(|error| AppError::Validation(format!("存储 endpoint 无效: {error}")))?;
            if parsed.host_str().is_none()
                || parsed.query().is_some()
                || parsed.fragment().is_some()
            {
                return Err(AppError::Validation(
                    "存储 endpoint 必须是有效主机地址，且不能包含查询参数或片段".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn snapshot(&self) -> StorageSnapshot {
        match self.provider {
            ProviderKind::Minio => StorageSnapshot {
                provider: self.provider,
                endpoint: self.providers.minio.endpoint.clone(),
                bucket: self.providers.minio.bucket.clone(),
                // MinIO 没有区域概念，但 S3 V4 签名必须有 region 段，未填写时按 SDK 默认值兜底。
                region: minio_region(&self.providers.minio.region),
                path_style: self.providers.minio.path_style,
            },
            ProviderKind::Oss => StorageSnapshot {
                provider: self.provider,
                endpoint: self.providers.oss.endpoint.clone(),
                bucket: self.providers.oss.bucket.clone(),
                region: self.providers.oss.region.clone(),
                path_style: false,
            },
            ProviderKind::Cos => StorageSnapshot {
                provider: self.provider,
                endpoint: self.providers.cos.endpoint.clone(),
                bucket: self.providers.cos.bucket.clone(),
                region: self.providers.cos.region.clone(),
                path_style: false,
            },
        }
    }

    pub fn credentials(&self) -> (&str, &str) {
        match self.provider {
            ProviderKind::Minio => (
                &self.providers.minio.access_key,
                &self.providers.minio.secret_key,
            ),
            ProviderKind::Oss => (
                &self.providers.oss.access_key_id,
                &self.providers.oss.access_key_secret,
            ),
            ProviderKind::Cos => (
                &self.providers.cos.secret_id,
                &self.providers.cos.secret_key,
            ),
        }
    }

    pub fn with_snapshot(&self, snapshot: &StorageSnapshot) -> AppResult<Self> {
        let mut value = self.clone();
        // 设置中可保留其他 provider 的凭据；旧文件按自身快照选择类型和地址。
        value.provider = snapshot.provider;
        match snapshot.provider {
            ProviderKind::Minio => {
                value.providers.minio.endpoint = snapshot.endpoint.clone();
                value.providers.minio.bucket = snapshot.bucket.clone();
                value.providers.minio.region = snapshot.region.clone();
                value.providers.minio.path_style = snapshot.path_style;
            }
            ProviderKind::Oss => {
                value.providers.oss.endpoint = snapshot.endpoint.clone();
                value.providers.oss.bucket = snapshot.bucket.clone();
                value.providers.oss.region = snapshot.region.clone();
            }
            ProviderKind::Cos => {
                value.providers.cos.endpoint = snapshot.endpoint.clone();
                value.providers.cos.bucket = snapshot.bucket.clone();
                value.providers.cos.region = snapshot.region.clone();
            }
        }
        value.validate()?;
        Ok(value)
    }
}

pub fn validate_value(value: &serde_json::Value) -> AppResult<()> {
    let parsed: StorageConfig = serde_json::from_value(value.clone())
        .map_err(|error| AppError::Validation(format!("存储配置格式无效: {error}")))?;
    // 允许只覆盖部分字段；完整凭据校验在合并后的生效配置上执行。
    if parsed.max_file_size == 0 || parsed.multipart_threshold == 0 || parsed.part_size == 0 {
        return Err(AppError::Validation("文件大小和分片参数必须大于 0".into()));
    }
    Ok(())
}

pub fn defaults() -> serde_json::Value {
    serde_json::to_value(StorageConfig::default()).expect("存储默认配置可序列化")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_provider_and_part_limits() {
        assert!(ProviderKind::parse("s3").is_err());
        let mut config = StorageConfig::default();
        config.part_size = 1024;
        assert!(config.validate().is_err());
    }

    #[test]
    fn partial_override_is_accepted() {
        assert!(validate_value(&serde_json::json!({"enabled": true})).is_ok());
    }

    #[test]
    fn disabled_storage_does_not_require_credentials() {
        assert!(StorageConfig::default().validate().is_ok());
    }

    #[test]
    fn minio_region_is_optional_and_defaults_to_us_east_1() {
        let mut config = StorageConfig::default();
        config.enabled = true;
        config.provider = ProviderKind::Minio;
        config.providers.minio.endpoint = "https://minio.example.com".into();
        config.providers.minio.bucket = "private".into();
        config.providers.minio.region = String::new();
        config.providers.minio.access_key = "AK".into();
        config.providers.minio.secret_key = "SK".into();
        config.validate().expect("MinIO 允许留空 region");
        assert_eq!(config.snapshot().region, "us-east-1");

        config.providers.minio.region = "cn-north-1".into();
        assert_eq!(config.snapshot().region, "cn-north-1");

        // OSS / COS 仍然强制填写 region。
        config.provider = ProviderKind::Oss;
        config.providers.oss.bucket = "bucket".into();
        config.providers.oss.region = String::new();
        config.providers.oss.endpoint = "oss-cn-hangzhou.aliyuncs.com".into();
        config.providers.oss.access_key_id = "AK".into();
        config.providers.oss.access_key_secret = "SK".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn accepts_plan_json_field_names() {
        let parsed: StorageConfig = serde_json::from_value(serde_json::json!({
            "max_file_size": 1024,
            "multipart_threshold": 512,
            "part_size": 5242880,
            "providers": {"minio": {"path_style": true}}
        }))
        .unwrap();
        assert_eq!(parsed.max_file_size, 1024);
        assert!(parsed.providers.minio.path_style);
    }
}
