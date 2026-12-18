//! AxBoot 框架入口：配置加载 → 数据库与缓存 → 表结构同步 → 种子数据 → 路由装配。

mod migration;
mod platform;
mod routes;
mod shared;

pub mod auth {
    pub use crate::shared::auth::*;
}
pub mod config {
    pub use crate::shared::config::*;
}
pub mod db {
    pub use crate::shared::db::*;
}
pub mod entities {
    /// 列元数据。由 `entity-meta` 的 `#[table_meta]` 宏在编译期展开，
    /// 供建表（auto_schema）、表格导入导出（grid）、实体元数据（entity_metadata）共用。
    #[derive(Debug, Clone, Copy)]
    pub struct ColumnMeta {
        pub name: &'static str,
        pub comment: &'static str,
        pub label: Option<&'static str>,
        pub audit: bool,
        pub max_length: Option<usize>,
        pub min_length: Option<usize>,
        pub example: Option<&'static str>,
        pub format: Option<&'static str>,
        /// 显式 PostgreSQL 字段类型；未指定时由 auto_schema 的集中映射表推导。
        pub db_type: Option<&'static str>,
        /// 是否主键。
        pub primary_key: bool,
        /// 是否允许为空（`Option<T>` 自动为 true）。
        pub nullable: bool,
        /// Rust 类型标识，供表格导入导出推导单元格类型。
        pub rust_type: &'static str,
        /// 不参与表格导出与导入模板。
        pub grid_hidden: bool,
        /// 是否允许通过导入写入。
        pub grid_import: bool,
        /// 归属列（按此列做隔离）。
        pub scope: bool,
        /// 是否进入动态过滤白名单，由 `#[column_meta(filter)]` 标记。
        pub filterable: bool,
        /// 枚举中文标签 (代码, 中文)，由 `#[column_meta(labels = ...)]` 声明。
        pub labels: &'static [(&'static str, &'static str)],
        /// 小数位数。
        pub grid_scale: Option<u16>,
        /// 数值 0 显示为「不限」。
        pub grid_zero_unlimited: bool,
        /// 时间列存的是本地墙钟（非 UTC）：导出原样输出，不做时区换算。
        pub grid_naive_local: bool,
        /// 数据库默认值字面量（如 0 / MIXED / now()）。
        pub default_value: Option<&'static str>,
    }
}
pub mod errors {
    pub use crate::shared::errors::*;
}
pub mod middleware {
    pub use crate::shared::middleware::*;
}

use crate::shared::config::Config;
use crate::shared::db::AppState;
use crate::shared::middleware::operation_log::log_middleware;
use axum::extract::DefaultBodyLimit;
use axum::http::{Method, StatusCode};
use axum::middleware::from_fn_with_state;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::cors::{Any, CorsLayer};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 先加载 .env：SQL 日志开关必须在日志订阅器初始化前确定。
    let _ = dotenvy::dotenv();
    let log_sql = shared::config::sql_log_enabled();
    let mut filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "axboot=info,tower_http=debug".into());
    // 开关优先于 RUST_LOG：开启时输出 sqlx 语句日志，关闭时即使 RUST_LOG=debug 也不打印 SQL。
    let sql_directive = if log_sql { "sqlx=debug" } else { "sqlx=warn" };
    if let Ok(directive) = sql_directive.parse::<tracing_subscriber::filter::Directive>() {
        filter = filter.add_directive(directive);
    }
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();

    tracing::info!(
        sql_log = log_sql,
        "SQL 日志已{}",
        if log_sql { "开启" } else { "关闭" }
    );

    tracing::info!("Validating automatically registered routes...");
    crate::shared::routes::validate_routes().map_err(|error| anyhow::anyhow!(error))?;

    tracing::info!("Loading configuration...");
    let config = Config::load()?;

    if let Err(error) = shared::crypto::validate_key(&config.credential_encryption_key) {
        tracing::warn!(
            error = %shared::errors::redact_sensitive(&error.to_string()),
            "凭据加密密钥不可用，系统设置与对象存储凭据将无法解密；请检查 CREDENTIAL_ENCRYPTION_KEY"
        );
    }

    // 初始化雪花 ID 生成器（迁移里的种子数据也会用到，必须先于 AppState::new）
    shared::idgen::init(&config.id_generator);

    tracing::info!("Initializing database connections...");
    let state = AppState::new(config.clone()).await?;

    // 启动进程内定时任务调度器（读取 public.scheduled_tasks 中启用的任务）
    shared::scheduler::init(state.clone()).await?;

    // 创建路由
    // layer 执行顺序（由外到内）：Cors → log_middleware → CatchPanic → handler。
    // CatchPanic 靠内放置，确保 panic 被捕获为 500 信封后，日志中间件仍能采到该响应。
    let app = routes::api_routes(state.clone())?
        .with_state(state.clone())
        .layer(CatchPanicLayer::custom(
            |payload: Box<dyn std::any::Any + Send + 'static>| {
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("non-string panic payload");
                let detail = shared::errors::InternalErrorDetail::capture("Panic", message, None);
                tracing::error!(error = %detail.summary, "handler panic");
                let mut response = shared::response::error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    500,
                    "服务器内部错误，请稍后重试",
                );
                // panic 在 CatchPanic 捕获时已经展开，原始堆栈由 panic hook 输出；
                // 错误日志至少保留 panic 内容，并明确标记堆栈不可用。
                response.extensions_mut().insert(detail);
                response
            },
        ))
        .layer(from_fn_with_state(state.clone(), shared::i18n::middleware))
        .layer(from_fn_with_state(state.clone(), log_middleware))
        // 单次请求体上限；按业务需要调整（大文件建议走对象存储直传）。
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
                .allow_headers(Any),
        );

    let addr = format!("{}:{}", config.server.host, config.server.port);
    tracing::info!("AxBoot listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}