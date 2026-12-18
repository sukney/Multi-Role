use crate::shared::cache::CacheService;
use crate::shared::config::{Config, DatabaseConfig, DatabaseInfo};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::translation::TranslationCache;
use sea_orm::{ConnectOptions, Database, DatabaseConnection, DbBackend};
use sqlx::{postgres::PgConnectOptions, Pool, Postgres};
use std::sync::Arc;
use tokio::sync::Semaphore;

/// 所有 PostgreSQL 连接统一使用 UTC 会话时区，保证数据库默认时间也遵循 UTC 约定。
fn utc_postgres_options(url: &str) -> AppResult<PgConnectOptions> {
    url.parse::<PgConnectOptions>()
        .map(|options| options.options([("timezone", "UTC")]))
        .map_err(|error| AppError::internal(format!("invalid postgres connection URL: {error}")))
}

/// 应用全局状态。
///
/// 平台端只有一套数据库：所有业务表都在 `public` Schema，
/// 不维护多套连接缓存与数据隔离策略。
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub info: Arc<DatabaseInfo>,
    pub public_db: DatabaseConnection,
    pub sqlx_pool: Pool<Postgres>,
    /// 缓存（内存或 Redis，由 `CACHE_BACKEND` 决定）；不可用时业务自动回源数据库。
    pub cache: Arc<CacheService>,
    /// 已启用的数据库译文，响应翻译时无需重复查询数据库。
    pub translation_cache: Arc<TranslationCache>,
    /// 限制异步日志写入并发，避免突发写请求耗尽内存与数据库连接。
    pub log_semaphore: Arc<Semaphore>,
}

impl AppState {
    pub async fn new(config: Config) -> AppResult<Self> {
        // 解析数据库连接信息
        let info = config.database.parse_info()?;
        let info = Arc::new(info);

        // 第一步: 确保数据库存在
        tracing::info!("Ensuring database '{}' exists...", info.name);
        ensure_database(&info).await?;

        let public_db = Self::create_seaorm_connection(&config.database).await?;
        let sqlx_pool = Self::create_sqlx_pool(&config).await?;
        let cache = Arc::new(CacheService::connect(&config.cache, &config.redis).await);

        // 结构同步与种子数据分离：auto_schema 负责全部 DDL，migration 只写初始数据。
        if config.database.sync_platform_schema_on_start {
            tracing::info!("Synchronizing public schema...");
            crate::shared::auto_schema::ensure_public_schema(&public_db).await?;
        } else {
            tracing::info!("Public schema sync skipped (SYNC_PLATFORM_SCHEMA_ON_START=false)");
        }
        // 内置定时任务：SEED=false 时也补齐缺失的任务行，否则新加的内置任务永远不出现。
        crate::migration::ensure_builtin_scheduled_tasks(&public_db).await?;
        if config.database.seed_data_on_start {
            crate::migration::seed_public_data(&public_db).await?;
        } else {
            tracing::info!("Startup seed data skipped (SEED_DATA_ON_START=false)");
        }
        // 缓存测试属于固定功能入口；未同步结构且未种子时需要预先存在完整表结构。
        if config.database.sync_platform_schema_on_start || config.database.seed_data_on_start {
            crate::migration::ensure_cache_menu(&public_db).await?;
        }

        let state = Self {
            config: Arc::new(config),
            info: info.clone(),
            public_db,
            sqlx_pool,
            cache,
            translation_cache: Arc::new(TranslationCache::default()),
            log_semaphore: Arc::new(Semaphore::new(32)),
        };

        let seeded = if state.config.database.seed_data_on_start {
            crate::shared::translation::seed_builtin_entries(&state.sqlx_pool).await?
        } else {
            tracing::info!("Built-in translation seed data skipped (SEED_DATA_ON_START=false)");
            0
        };
        let cached =
            crate::shared::translation::reload_cache(&state.sqlx_pool, &state.translation_cache)
                .await?;
        tracing::info!(
            "Translation cache loaded: {cached} entries, {seeded} built-in items seeded"
        );

        Ok(state)
    }

    async fn create_seaorm_connection(config: &DatabaseConfig) -> AppResult<DatabaseConnection> {
        // SQL 日志由 DB_LOG_SQL 控制：开启时输出语句与结果，关闭时完全不打印。
        let log_level = if config.log_sql {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Warn
        };
        // 远程数据库在连接回收后可能仍有短暂窗口无法建连，这里做几次重试。
        let mut last_err = None;
        for attempt in 1..=5 {
            let mut opts = ConnectOptions::new(config.url.clone());
            // 远程数据库连接数有限，缩小单池规模并把最小连接数设为 0，
            // 避免空闲连接长期占用导致后续请求获取连接超时。
            opts.max_connections(2)
                .min_connections(0)
                .acquire_timeout(std::time::Duration::from_secs(20))
                .idle_timeout(std::time::Duration::from_secs(120))
                .sqlx_logging(config.log_sql)
                .sqlx_logging_level(log_level)
                .map_sqlx_postgres_opts(|options| options.options([("timezone", "UTC")]));

            match Database::connect(opts).await {
                Ok(conn) => return Ok(conn),
                Err(e) => {
                    tracing::warn!("sea-orm connect attempt {} failed: {}", attempt, e);
                    last_err = Some(e);
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
        }
        Err(AppError::internal(format!(
            "sea-orm connect error: {}",
            last_err.unwrap()
        )))
    }

    async fn create_sqlx_pool(config: &Config) -> AppResult<Pool<Postgres>> {
        // 远程数据库在连接回收后可能仍有短暂窗口无法建连，这里做几次重试。
        let mut last_err = None;
        for attempt in 1..=5 {
            let connect_options = utc_postgres_options(&config.database.url)?;
            match sqlx::postgres::PgPoolOptions::new()
                .max_connections(config.database.max_connections)
                .min_connections(config.database.min_connections)
                .acquire_timeout(config.acquire_timeout())
                .idle_timeout(config.idle_timeout())
                .connect_with(connect_options)
                .await
            {
                Ok(pool) => return Ok(pool),
                Err(e) => {
                    tracing::warn!("sqlx pool connect attempt {} failed: {}", attempt, e);
                    last_err = Some(e);
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
        }
        Err(AppError::internal(format!(
            "sqlx pool error: {}",
            last_err.unwrap()
        )))
    }

    pub fn backend(&self) -> DbBackend {
        self.public_db.get_database_backend()
    }

    #[cfg(test)]
    pub(crate) async fn for_tests() -> Self {
        let mut config = Config::load().expect("test configuration should load");
        config.cache.backend = crate::shared::config::CacheBackend::Memory;
        let cache = Arc::new(CacheService::connect(&config.cache, &config.redis).await);
        let database_url = "postgres://postgres:postgres@127.0.0.1:5432/axboot";
        let info = Arc::new(DatabaseInfo::from_url(database_url).expect("valid test database URL"));
        let sqlx_pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy(database_url)
            .expect("lazy test pool should initialize");
        Self {
            config: Arc::new(config),
            info,
            public_db: DatabaseConnection::default(),
            sqlx_pool,
            cache,
            translation_cache: Arc::new(TranslationCache::default()),
            log_semaphore: Arc::new(Semaphore::new(1)),
        }
    }
}

// ============================================================================
// 数据库初始化 / 迁移
// ============================================================================

/// 检查并创建目标数据库 (使用 postgres 系统库连接)
async fn ensure_database(info: &DatabaseInfo) -> AppResult<()> {
    let admin_url = info.admin_url();
    tracing::debug!(
        "Connecting to postgres admin at: {}:{}/{} (sslmode=disable)",
        info.host,
        info.port,
        info.user
    );

    // 用单连接 admin 池：先抢到一个连接就立即清理目标库的残留连接，
    // 避免因服务端 max_connections 被占满而连不上。
    let admin_options = utc_postgres_options(&admin_url)?;
    let admin_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(20))
        .connect_with(admin_options)
        .await
        .map_err(|e| AppError::internal(format!("cannot connect to postgres admin db: {}", e)))?;
    tracing::info!("Connected to postgres admin database");

    // 检查数据库是否存在
    let exists: Option<(String,)> =
        sqlx::query_as("SELECT datname FROM pg_database WHERE datname = $1")
            .bind(&info.name)
            .fetch_optional(&admin_pool)
            .await
            .map_err(|e| AppError::internal(format!("check database existence error: {}", e)))?;

    if exists.is_none() {
        tracing::info!("Database '{}' not found, creating...", info.name);
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE {}",
            quote_identifier(&info.name)
        )))
        .execute(&admin_pool)
        .await
        .map_err(|e| AppError::internal(format!("create database error: {}", e)))?;
        tracing::info!("Database '{}' created successfully", info.name);
    } else {
        tracing::info!("Database '{}' already exists", info.name);
    }

    admin_pool.close().await;
    Ok(())
}

/// 把标识符加上双引号, 防止 SQL 注入 (对数据库名/用户名)
fn quote_identifier(s: &str) -> String {
    let escaped = s.replace('"', "\"\"");
    format!("\"{}\"", escaped)
}
