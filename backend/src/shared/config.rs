use serde::{Deserialize, Serialize};
use std::time::Duration;

const REDACTED: &str = "[REDACTED]";

#[derive(Deserialize, Clone)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    /// 缓存后端与键前缀；按 `CACHE_BACKEND` 选择内存或 Redis。
    pub cache: CacheConfig,
    pub auth: AuthConfig,
    pub id_generator: IdGeneratorConfig,
    pub i18n: I18nConfig,
    pub mqtt: MqttConfig,
    /// 系统设置、对象存储等凭据的加密密钥；支持 32 字节原始密钥、64 位十六进制或 Base64 编码的 32 字节密钥。
    pub credential_encryption_key: String,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Config")
            .field("server", &self.server)
            .field("database", &self.database)
            .field("redis", &self.redis)
            .field("cache", &self.cache)
            .field("auth", &self.auth)
            .field("id_generator", &self.id_generator)
            .field("i18n", &self.i18n)
            .field("mqtt", &self.mqtt)
            .field(
                "credential_encryption_key",
                &if self.credential_encryption_key.is_empty() {
                    "<unset>"
                } else {
                    "<redacted>"
                },
            )
            .finish()
    }
}

#[derive(Deserialize, Clone)]
pub struct I18nConfig {
    /// 是否按请求语言翻译后端响应消息；关闭时保持中文。
    pub enabled: bool,
    /// 请求未指定语言时的默认语言，支持 zh-CN 和 en。
    pub default_language: String,
    /// 是否在缺失翻译项时自动调用 AI 兼容接口。
    pub auto_translate: bool,
    /// AI 兼容接口密钥，仅从环境变量读取，不返回前端。
    pub translation_api_key: String,
    /// AI 兼容接口 Base URL，例如 https://api.openai.com/v1。
    pub translation_base_url: String,
    /// AI 兼容接口模型名称。
    pub translation_model: String,
    /// 单次自动翻译请求超时秒数。
    pub translation_timeout_seconds: u64,
}

impl I18nConfig {
    pub fn translation_provider_ready(&self) -> bool {
        !self.translation_api_key.trim().is_empty()
            && !self.translation_base_url.trim().is_empty()
            && !self.translation_model.trim().is_empty()
    }

    pub fn auto_translation_ready(&self) -> bool {
        self.auto_translate && self.translation_provider_ready()
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct MqttConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub client_id: String,
    pub username: String,
    pub password: String,
    pub keep_alive_seconds: u64,
}

impl std::fmt::Debug for MqttConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MqttConfig")
            .field("enabled", &self.enabled)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("client_id", &self.client_id)
            .field("username", &self.username)
            .field(
                "password",
                &if self.password.is_empty() {
                    "<unset>"
                } else {
                    "<redacted>"
                },
            )
            .field("keep_alive_seconds", &self.keep_alive_seconds)
            .finish()
    }
}

impl std::fmt::Debug for I18nConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("I18nConfig")
            .field("enabled", &self.enabled)
            .field("default_language", &self.default_language)
            .field("auto_translate", &self.auto_translate)
            .field(
                "translation_api_key",
                &if self.translation_api_key.is_empty() {
                    "<unset>"
                } else {
                    "<redacted>"
                },
            )
            .field("translation_base_url", &self.translation_base_url)
            .field("translation_model", &self.translation_model)
            .field(
                "translation_timeout_seconds",
                &self.translation_timeout_seconds,
            )
            .finish()
    }
}

/// 雪花 ID 生成器配置（对应 yitter IdGeneratorOptions）
///
/// 默认 WorkerIdBitLength=6 + SeqBitLength=6，生成的 ID 远小于 2^53，
/// 前端 JavaScript 用 number 承载不会丢精度。
#[derive(Debug, Deserialize, Clone)]
pub struct IdGeneratorConfig {
    /// 雪花计算方法（1-漂移算法|2-传统算法），默认 1
    pub method: u8,
    /// 基础时间（ms），默认 2020-02-20 02:20:02
    pub base_time: i64,
    /// 机器码，必须由外部设定，最大值 2^WorkerIdBitLength - 1
    pub worker_id: u32,
    /// 机器码位长，默认 6，取值 [1, 15]（要求 SeqBitLength + WorkerIdBitLength <= 22）
    pub worker_id_bit_length: u8,
    /// 序列数位长，默认 6，取值 [3, 21]
    pub seq_bit_length: u8,
    /// 最大序列数，默认 0 表示取 2^SeqBitLength - 1
    pub max_seq_number: u32,
    /// 最小序列数（保留位），默认 5，取值 [5, MaxSeqNumber]
    pub min_seq_number: u32,
    /// 最大漂移次数（含），默认 2000
    pub top_over_cost_count: u32,
}

impl IdGeneratorConfig {
    pub fn default_for(worker_id: u32) -> Self {
        Self {
            method: 1,
            base_time: 1582136402000,
            worker_id,
            worker_id_bit_length: 6,
            seq_bit_length: 6,
            max_seq_number: 0,
            min_seq_number: 5,
            top_over_cost_count: 2000,
        }
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    /// 全量 Schema 同步的最大并发数；过多会耗尽数据库连接。
    pub schema_sync_concurrency: usize,
}

#[derive(Deserialize, Clone)]
pub struct DatabaseConfig {
    pub url: String,
    /// 启动时是否同步 public 平台表结构。
    pub sync_platform_schema_on_start: bool,
    /// 启动时是否插入或补齐种子数据；关闭时只执行表结构迁移。
    pub seed_data_on_start: bool,
    /// 是否输出 SQL 语句日志；关闭时不打印任何 SQL。
    pub log_sql: bool,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout_seconds: u64,
    pub idle_timeout_seconds: u64,
}

impl std::fmt::Debug for DatabaseConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DatabaseConfig")
            .field("url", &REDACTED)
            .field(
                "sync_platform_schema_on_start",
                &self.sync_platform_schema_on_start,
            )
            .field("seed_data_on_start", &self.seed_data_on_start)
            .field("log_sql", &self.log_sql)
            .field("max_connections", &self.max_connections)
            .field("min_connections", &self.min_connections)
            .field("acquire_timeout_seconds", &self.acquire_timeout_seconds)
            .field("idle_timeout_seconds", &self.idle_timeout_seconds)
            .finish()
    }
}

/// 缓存后端类型：进程内存 / Redis / 关闭。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CacheBackend {
    /// 进程内内存缓存：零依赖，单实例有效，多实例各自持有副本。
    #[default]
    Memory,
    /// Redis 共享缓存：多实例共享，连接失败时自动降级为直接读库。
    Redis,
    /// 关闭缓存：所有读取都回源数据库。
    Disabled,
}

impl CacheBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Redis => "redis",
            Self::Disabled => "disabled",
        }
    }

    /// 解析 `CACHE_BACKEND` 取值，无法识别时返回 None。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "memory" | "local" | "in-process" | "in_process" => Some(Self::Memory),
            "redis" | "distributed" => Some(Self::Redis),
            "disabled" | "none" | "off" => Some(Self::Disabled),
            _ => None,
        }
    }
}

/// 缓存通用配置（后端类型、键前缀、默认 TTL）。
#[derive(Debug, Clone, Deserialize)]
pub struct CacheConfig {
    pub backend: CacheBackend,
    pub key_prefix: String,
    pub default_ttl_seconds: u64,
    /// 部门全量缓存 TTL（秒）；0 表示不过期，只依赖写操作主动失效。
    pub org_ttl_seconds: u64,
}

#[derive(Deserialize, Clone)]
pub struct RedisConfig {
    pub url: String,
    pub connect_timeout_seconds: u64,
}

impl std::fmt::Debug for RedisConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedisConfig")
            .field("url", &REDACTED)
            .field("connect_timeout_seconds", &self.connect_timeout_seconds)
            .finish()
    }
}

/// 从 DATABASE_URL 中解析出来的关键信息
#[derive(Clone)]
pub struct DatabaseInfo {
    pub user: String,
    pub password: String,
    pub host: String,
    pub port: u16,
    pub name: String,
    pub url: String,
}

impl std::fmt::Debug for DatabaseInfo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DatabaseInfo")
            .field("user", &self.user)
            .field("password", &REDACTED)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("name", &self.name)
            .field("url", &REDACTED)
            .finish()
    }
}

impl DatabaseInfo {
    /// 从形如 postgres://user:pass@host:port/dbname 的 URL 中解析
    pub fn from_url(url: &str) -> anyhow::Result<Self> {
        let trimmed = url
            .trim()
            .trim_start_matches("postgres://")
            .trim_start_matches("postgresql://");
        // 拆分 user:pass@host:port/dbname
        let (user_pass, rest) = trimmed
            .split_once('@')
            .ok_or_else(|| anyhow::anyhow!("invalid database url (missing @): {}", url))?;
        let (user, password) = user_pass
            .split_once(':')
            .ok_or_else(|| anyhow::anyhow!("invalid database url (missing password): {}", url))?;
        let (host_port, dbname_with_q) = rest
            .split_once('/')
            .ok_or_else(|| anyhow::anyhow!("invalid database url (missing /): {}", url))?;
        let dbname = dbname_with_q.split('?').next().unwrap_or("").to_string();
        let (host, port) = match host_port.split_once(':') {
            Some((h, p)) => (
                h.to_string(),
                p.parse::<u16>()
                    .map_err(|e| anyhow::anyhow!("invalid port {}: {}", p, e))?,
            ),
            None => (host_port.to_string(), 5432),
        };
        Ok(Self {
            user: user.to_string(),
            password: password.to_string(),
            host,
            port,
            name: dbname,
            url: url.to_string(),
        })
    }

    /// 生成指向 postgres 默认数据库的连接串（用于 CREATE DATABASE）
    pub fn admin_url(&self) -> String {
        format!(
            "postgres://{}:{}@{}:{}/postgres?sslmode=disable",
            self.user, self.password, self.host, self.port
        )
    }
}

impl DatabaseConfig {
    pub fn parse_info(&self) -> anyhow::Result<DatabaseInfo> {
        DatabaseInfo::from_url(&self.url)
    }
}

#[derive(Deserialize, Clone)]
pub struct AuthConfig {
    /// 平台管理 JWT 密钥
    pub platform_jwt_secret: String,
    /// JWT 过期秒数
    pub jwt_expire_seconds: i64,
    /// 连续登录失败达到该次数即锁定账号
    pub max_login_failed: i32,
    /// 账号锁定时长（分钟）
    pub lock_minutes: i64,
}

impl std::fmt::Debug for AuthConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuthConfig")
            .field("platform_jwt_secret", &REDACTED)
            .field("jwt_expire_seconds", &self.jwt_expire_seconds)
            .field("max_login_failed", &self.max_login_failed)
            .field("lock_minutes", &self.lock_minutes)
            .finish()
    }
}

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        let _ = dotenvy::dotenv();

        let host = std::env::var("SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port: u16 = std::env::var("SERVER_PORT")
            .unwrap_or_else(|_| "3000".to_string())
            .parse()
            .unwrap_or(3000);

        let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://postgres:postgres@localhost:5432/axboot".to_string()
        });
        let redis = RedisConfig {
            url: std::env::var("REDIS_URL")
                .unwrap_or_else(|_| "redis://127.0.0.1:6379/0".to_string())
                .trim()
                .to_string(),
            connect_timeout_seconds: env_parse("REDIS_CONNECT_TIMEOUT_SECONDS", 3).clamp(1, 30),
        };
        // 缓存后端：memory（默认，零依赖）/ redis（多实例共享）/ disabled（全部回源）。
        let cache = CacheConfig {
            backend: std::env::var("CACHE_BACKEND")
                .ok()
                .and_then(|value| CacheBackend::parse(&value))
                .unwrap_or_default(),
            key_prefix: std::env::var("CACHE_KEY_PREFIX")
                .or_else(|_| std::env::var("REDIS_KEY_PREFIX"))
                .unwrap_or_else(|_| "axboot:".to_string())
                .trim()
                .to_string(),
            default_ttl_seconds: env_parse(
                "CACHE_DEFAULT_TTL_SECONDS",
                env_parse("REDIS_DEFAULT_TTL_SECONDS", 300),
            )
            .clamp(1, 86_400),
            org_ttl_seconds: env_parse("ORG_CACHE_TTL_SECONDS", 60).min(86_400),
        };

        // 雪花 ID 生成器配置（环境变量，未设置取 yitter 默认值）
        let id_generator = IdGeneratorConfig::default_for(env_parse("ID_WORKER_ID", 1))
            .with_method(env_parse("ID_METHOD", 1))
            .with_base_time(env_parse("ID_BASE_TIME", 1582136402000))
            .with_worker_id_bit_length(env_parse("ID_WORKER_ID_BIT_LENGTH", 6))
            .with_seq_bit_length(env_parse("ID_SEQ_BIT_LENGTH", 6))
            .with_max_seq_number(env_parse("ID_MAX_SEQ_NUMBER", 0))
            .with_min_seq_number(env_parse("ID_MIN_SEQ_NUMBER", 5))
            .with_top_over_cost_count(env_parse("ID_TOP_OVER_COST_COUNT", 2000));

        Ok(Self {
            server: ServerConfig {
                host,
                port,
                schema_sync_concurrency: env_parse("SCHEMA_SYNC_CONCURRENCY", 4).clamp(1, 16),
            },
            database: DatabaseConfig {
                url: database_url,
                sync_platform_schema_on_start: env_bool("SYNC_PLATFORM_SCHEMA_ON_START", false),
                seed_data_on_start: env_bool("SEED_DATA_ON_START", false),
                log_sql: sql_log_enabled(),
                max_connections: std::env::var("DB_MAX_CONN")
                    .unwrap_or_else(|_| "2".to_string())
                    .parse()
                    .unwrap_or(2),
                min_connections: std::env::var("DB_MIN_CONN")
                    .unwrap_or_else(|_| "0".to_string())
                    .parse()
                    .unwrap_or(0),
                acquire_timeout_seconds: std::env::var("DB_ACQUIRE_TIMEOUT")
                    .unwrap_or_else(|_| "20".to_string())
                    .parse()
                    .unwrap_or(20),
                idle_timeout_seconds: std::env::var("DB_IDLE_TIMEOUT")
                    .unwrap_or_else(|_| "300".to_string())
                    .parse()
                    .unwrap_or(300),
            },
            redis,
            cache,
            mqtt: MqttConfig {
                enabled: env_bool("MQTT_ENABLED", true),
                host: std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
                port: env_parse("MQTT_PORT", 1883),
                client_id: std::env::var("MQTT_CLIENT_ID")
                    .unwrap_or_else(|_| "axboot-site".to_string()),
                username: std::env::var("MQTT_USERNAME").unwrap_or_default(),
                password: std::env::var("MQTT_PASSWORD").unwrap_or_default(),
                keep_alive_seconds: env_parse("MQTT_KEEP_ALIVE_SECONDS", 30),
            },
            auth: AuthConfig {
                platform_jwt_secret: std::env::var("PLATFORM_JWT_SECRET")
                    .unwrap_or_else(|_| "change-me-platform-secret-in-production".to_string()),
                jwt_expire_seconds: std::env::var("JWT_EXPIRE_SECONDS")
                    .unwrap_or_else(|_| "3600".to_string())
                    .parse()
                    .unwrap_or(3600),
                max_login_failed: env_parse("MAX_LOGIN_FAILED", 3).max(1),
                lock_minutes: env_parse("LOCK_MINUTES", 5).max(1),
            },
            id_generator,
            i18n: I18nConfig {
                enabled: env_bool("I18N_ENABLED", false),
                default_language: std::env::var("I18N_DEFAULT_LANGUAGE")
                    .unwrap_or_else(|_| "zh-CN".to_string())
                    .trim()
                    .to_string(),
                auto_translate: env_bool("I18N_AUTO_TRANSLATE", false),
                translation_api_key: std::env::var("I18N_TRANSLATION_API_KEY")
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                translation_base_url: std::env::var("I18N_TRANSLATION_BASE_URL")
                    .unwrap_or_else(|_| "https://api.openai.com/v1".to_string())
                    .trim()
                    .trim_end_matches('/')
                    .to_string(),
                translation_model: std::env::var("I18N_TRANSLATION_MODEL")
                    .unwrap_or_else(|_| "gpt-4o-mini".to_string())
                    .trim()
                    .to_string(),
                translation_timeout_seconds: env_parse("I18N_TRANSLATION_TIMEOUT_SECONDS", 20)
                    .clamp(1, 120),
            },
            credential_encryption_key: std::env::var("CREDENTIAL_ENCRYPTION_KEY")
                .or_else(|_| std::env::var("MESSAGE_ENCRYPTION_KEY"))
                .unwrap_or_default()
                .trim()
                .to_string(),
        })
    }

    pub fn acquire_timeout(&self) -> Duration {
        Duration::from_secs(self.database.acquire_timeout_seconds)
    }

    pub fn idle_timeout(&self) -> Duration {
        Duration::from_secs(self.database.idle_timeout_seconds)
    }
}

/// 从环境变量解析配置值，缺失或解析失败时返回默认值
fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<T>().ok())
        .unwrap_or(default)
}

/// SQL 日志开关：`DB_LOG_SQL`（兼容旧名 `LOG_SQL`），默认关闭。
pub(crate) fn sql_log_enabled() -> bool {
    env_bool("DB_LOG_SQL", env_bool("LOG_SQL", false))
}

/// 解析启动开关，兼容常见的布尔值写法。
pub(crate) fn env_bool(key: &str, default: bool) -> bool {
    std::env::var(key)
        .ok()
        .and_then(|value| parse_bool(&value))
        .unwrap_or(default)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl IdGeneratorConfig {
    pub fn with_method(mut self, v: u8) -> Self {
        self.method = v;
        self
    }
    pub fn with_base_time(mut self, v: i64) -> Self {
        self.base_time = v;
        self
    }
    pub fn with_worker_id_bit_length(mut self, v: u8) -> Self {
        self.worker_id_bit_length = v;
        self
    }
    pub fn with_seq_bit_length(mut self, v: u8) -> Self {
        self.seq_bit_length = v;
        self
    }
    pub fn with_max_seq_number(mut self, v: u32) -> Self {
        self.max_seq_number = v;
        self
    }
    pub fn with_min_seq_number(mut self, v: u32) -> Self {
        self.min_seq_number = v;
        self
    }
    pub fn with_top_over_cost_count(mut self, v: u32) -> Self {
        self.top_over_cost_count = v;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_bool, AuthConfig, DatabaseConfig, DatabaseInfo};

    #[test]
    fn parses_supported_boolean_values() {
        for value in ["true", "1", "yes", "on", " TRUE "] {
            assert_eq!(parse_bool(value), Some(true), "{value}");
        }
        for value in ["false", "0", "no", "off", " FALSE "] {
            assert_eq!(parse_bool(value), Some(false), "{value}");
        }
    }

    #[test]
    fn debug_output_redacts_database_and_auth_secrets() {
        let info = DatabaseInfo {
            user: "app".to_string(),
            password: "db-secret".to_string(),
            host: "localhost".to_string(),
            port: 5432,
            name: "axboot".to_string(),
            url: "postgres://app:db-secret@localhost:5432/axboot".to_string(),
        };
        let auth = AuthConfig {
            platform_jwt_secret: "platform-secret".to_string(),
            jwt_expire_seconds: 3600,
            max_login_failed: 3,
            lock_minutes: 5,
        };
        let database = DatabaseConfig {
            url: "postgres://app:db-secret@localhost:5432/axboot".to_string(),
            sync_platform_schema_on_start: false,
            seed_data_on_start: false,
            log_sql: false,
            max_connections: 2,
            min_connections: 0,
            acquire_timeout_seconds: 20,
            idle_timeout_seconds: 300,
        };
        let rendered = format!("info={info:?} auth={auth:?} database={database:?}");
        assert!(!rendered.contains("db-secret"));
        assert!(!rendered.contains("platform-secret"));
        assert!(rendered.contains("[REDACTED]"));
    }

    #[test]
    fn rejects_invalid_boolean_values() {
        assert_eq!(parse_bool(""), None);
        assert_eq!(parse_bool("maybe"), None);
    }
}
