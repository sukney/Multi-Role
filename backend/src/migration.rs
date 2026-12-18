//! 幂等种子数据。
//!
//! 本模块只写入初始数据，不创建或修改表结构；数据库结构统一由
//! [`crate::shared::auto_schema`] 负责。
//!
//! 新增业务模块时，建议在 `migration/` 下为它单独建一个文件（幂等插入、可重复执行），
//! 然后在这里注册并在 [`seed_public_data_inner`] 中按顺序调用。

mod features;
mod menu_features;
mod menus;
mod platform;

use anyhow::Result;
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};

/// 在表结构同步完成后写入平台及公共功能种子数据。
pub async fn seed_public_data(conn: &DatabaseConnection) -> Result<()> {
    let txn = conn.begin().await?;
    seed_public_data_inner(&txn).await?;
    txn.commit().await?;
    tracing::info!("public seed data initialized");
    Ok(())
}

async fn seed_public_data_inner(conn: &impl ConnectionTrait) -> Result<()> {
    menus::ensure_menu_structure(conn).await?;
    platform::seed_platform_admin(conn).await?;
    platform::seed_platform_rbac(conn).await?;
    menu_features::ensure_feature_menus(conn).await?;
    features::seed_scheduled_tasks(conn).await?;
    features::seed_settings_and_dictionary(conn).await?;
    platform::grant_admin_all_platform_menus(conn).await?;
    Ok(())
}

/// 缓存测试属于平台固定入口，即使关闭启动种子也补齐菜单与授权。
pub async fn ensure_cache_menu(conn: &impl ConnectionTrait) -> Result<()> {
    menu_features::ensure_cache_menu(conn).await
}

/// 内置定时任务：`SEED_DATA_ON_START=false` 时也幂等补齐缺失的任务行。
///
/// 否则新增一个内置任务在关闭种子的环境里永远不会出现在任务列表里，
/// 代码里的 `dispatch` 分支等于白写。已存在的任务行只同步名称与说明，
/// 不动管理员改过的 cron 与启停状态。
pub async fn ensure_builtin_scheduled_tasks(conn: &DatabaseConnection) -> Result<()> {
    features::seed_scheduled_tasks(conn).await
}