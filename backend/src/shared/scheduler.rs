//! 进程内定时任务调度器（仅平台级）。
//!
//! 设计要点（见 .trae/specs/scheduled-tasks/spec.md）：
//! - 内置固定任务：动作写死在 `dispatch`，管理员只能改 cron、看执行历史。
//! - `BUILTIN_JOBS` 是唯一事实来源：迁移种子 + 调度注册都读它。
//! - 调度用 `tokio-cron-scheduler` 0.15（内部 croner），校验 / next_run 统一用 `croner`，
//!   避免“校验用 A、调度用 B”导致的行为不一致。
//! - 全局单实例句柄（`SCHED` / `JOBS`），不侵入 `AppState`。多副本部署会各自触发（本次不加分布式锁）。

use std::collections::HashMap;
use std::future::Future;
use std::str::FromStr;
use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use croner::Cron;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use tokio::sync::{Mutex, RwLock};
use tokio_cron_scheduler::{Job, JobScheduler};
use uuid::Uuid;

use crate::platform::modules::base::scheduler::models::scheduled_task::{
    ActiveModel as TaskActiveModel, Column as TaskColumn, Entity as TaskEntity, Model as TaskModel,
};
use crate::platform::modules::base::scheduler::models::scheduled_task_log::ActiveModel as LogActiveModel;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};

/// 内置任务元信息 + 默认 cron。新增内置任务 = 往 `BUILTIN_JOBS` 加一项 + 在 `dispatch` 加分支。
pub struct BuiltinJob {
    pub code: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub default_cron: &'static str,
}

/// 内置任务注册表（6 字段 cron：秒 分 时 日 月 周）。
///
/// 框架只内置与业务无关的运维任务。业务周期任务建议在自己的模块里实现
/// `pub async fn some_sweep(state: &AppState) -> AppResult<usize>`，然后按注释说明
/// 追加到这里并补 `dispatch` 分支，即可获得「可改 cron、可看执行历史」的能力。
pub static BUILTIN_JOBS: &[BuiltinJob] = &[
    BuiltinJob {
        code: "heartbeat",
        name: "心跳任务",
        description: "演示任务，每分钟记录一次当前 UTC 时间",
        default_cron: "0 * * * * *",
    },
    BuiltinJob {
        code: "log_partition_maintain",
        name: "表分区维护",
        description: "遍历实体元数据注册的分区表，按各表策略补齐分区并清理超期分区",
        default_cron: "0 0 3 * * *",
    },
    BuiltinJob {
        code: "file_upload_cleanup",
        name: "过期上传清理",
        description: "中止过期的分片上传并删除过期单文件对象",
        default_cron: "0 */10 * * * *",
    },
    BuiltinJob {
        code: "file_deleted_purge",
        name: "软删除文件回收",
        description: "物理清除软删除超过 30 天的文件记录，控制 files 表膨胀",
        default_cron: "0 20 4 * * *",
    },
    BuiltinJob {
        code: "message_delivery_dispatch",
        name: "消息投递调度",
        description: "抢占待投递消息任务，按指数退避发送企业微信/钉钉/短信并记录投递日志",
        default_cron: "*/10 * * * * *",
    },
];

/// 全局调度器句柄；仅在任务登记并成功 start 后设置。
static SCHED: OnceLock<JobScheduler> = OnceLock::new();
/// code → 已登记 job 的 Uuid（供改 cron 后重排）
static JOBS: OnceLock<RwLock<HashMap<String, Uuid>>> = OnceLock::new();
/// 串行化初始化，避免并发 init 启动多个调度器。
static SCHED_INIT: Mutex<()> = Mutex::const_new(());
/// 串行化 job 增删与 JOBS 映射更新，避免并发重排互相覆盖。
static RESCHEDULE_LOCK: Mutex<()> = Mutex::const_new(());

/// 校验 cron 表达式（6 字段），非法返回 Validation 错误。
pub fn validate_cron(expr: &str) -> AppResult<()> {
    Cron::from_str(expr).map_err(|e| AppError::Validation(format!("非法 cron 表达式: {e}")))?;
    Ok(())
}

/// 计算下次执行时间（读时动态计算，不入库）。非法表达式或无下次发生返回 None。
pub fn next_run(expr: &str) -> Option<DateTime<Utc>> {
    let cron = Cron::from_str(expr).ok()?;
    cron.find_next_occurrence(&Utc::now(), false).ok()
}

/// 启动调度器：建句柄 → 从 DB 读取启用任务逐个登记 → start。幂等（重复调用直接返回）。
pub async fn init(state: AppState) -> AppResult<()> {
    let _guard = SCHED_INIT.lock().await;
    if SCHED.get().is_some() {
        return Ok(());
    }

    let sched = JobScheduler::new()
        .await
        .map_err(|e| AppError::internal(format!("scheduler init error: {e}")))?;
    JOBS.get_or_init(|| RwLock::new(HashMap::new()))
        .write()
        .await
        .clear();

    let tasks = TaskEntity::find()
        .filter(TaskColumn::Enabled.eq(true))
        .all(&state.public_db)
        .await?;

    let mut registered = 0usize;
    for t in tasks {
        // 单个任务表达式非法只告警，不影响其余任务与启动
        if let Err(e) = schedule_one(&sched, &state, &t).await {
            tracing::warn!("skip scheduling task {}: {}", t.code, e);
        } else {
            registered += 1;
        }
    }

    sched
        .start()
        .await
        .map_err(|e| AppError::internal(format!("scheduler start error: {e}")))?;
    SCHED
        .set(sched)
        .map_err(|_| AppError::internal("scheduler already initialized".to_string()))?;
    tracing::info!("scheduled task engine started ({registered} job(s) registered)");
    Ok(())
}

/// 按任务定义登记一个 job，并把 code→uuid 记入 `JOBS`。
async fn schedule_one(sched: &JobScheduler, state: &AppState, task: &TaskModel) -> AppResult<Uuid> {
    validate_cron(&task.cron)?;

    let st = state.clone();
    let code = task.code.clone();
    let job = Job::new_async(task.cron.as_str(), move |_uuid, _l| {
        let st = st.clone();
        let code = code.clone();
        Box::pin(async move {
            run_task(&st, &code).await;
        })
    })
    .map_err(|e| AppError::internal(format!("job build error for {}: {e}", task.code)))?;

    let uuid = sched
        .add(job)
        .await
        .map_err(|e| AppError::internal(format!("job add error for {}: {e}", task.code)))?;

    if let Some(map) = JOBS.get() {
        map.write().await.insert(task.code.clone(), uuid);
    }
    Ok(uuid)
}

async fn remove_registered_job<F, Fut>(code: &str, old: Uuid, remove: F) -> AppResult<()>
where
    F: FnOnce(Uuid) -> Fut,
    Fut: Future<Output = AppResult<()>>,
{
    remove(old).await?;
    if let Some(map) = JOBS.get() {
        map.write().await.remove(code);
    }
    Ok(())
}

async fn replace_registered_job<A, R, AF, RF>(
    code: &str,
    old: Option<Uuid>,
    add: A,
    mut remove: R,
) -> AppResult<()>
where
    A: FnOnce() -> AF,
    AF: Future<Output = AppResult<Uuid>>,
    R: FnMut(Uuid) -> RF,
    RF: Future<Output = AppResult<()>>,
{
    let new = add().await?;
    if let Some(old) = old.filter(|old| *old != new) {
        if let Err(error) = remove(old).await {
            if let Err(cleanup_error) = remove(new).await {
                tracing::error!("remove replacement job for {code} failed: {cleanup_error}");
            }
            if let Some(map) = JOBS.get() {
                map.write().await.insert(code.to_string(), old);
            }
            return Err(AppError::internal(format!(
                "remove old job for {code} failed: {error}"
            )));
        }
    }
    if let Some(map) = JOBS.get() {
        map.write().await.insert(code.to_string(), new);
    }
    Ok(())
}

/// 改 cron / 启停后重排：先登记新 job 再移除旧 job，失败时返回错误供调用方感知。
pub async fn reschedule(state: &AppState, task: &TaskModel) -> AppResult<()> {
    let _guard = RESCHEDULE_LOCK.lock().await;
    let Some(sched) = SCHED.get() else {
        // 调度器尚未启动（如测试环境），忽略
        return Ok(());
    };

    let old = match JOBS.get() {
        Some(map) => map.read().await.get(&task.code).copied(),
        None => None,
    };
    if !task.enabled {
        if let Some(old) = old {
            remove_registered_job(&task.code, old, |id| async move {
                sched.remove(&id).await.map_err(|e| {
                    AppError::internal(format!("remove job for {} failed: {e}", task.code))
                })
            })
            .await?;
        }
        return Ok(());
    }

    replace_registered_job(
        &task.code,
        old,
        || schedule_one(sched, state, task),
        |id| async move {
            sched.remove(&id).await.map_err(|e| {
                AppError::internal(format!("remove job for {} failed: {e}", task.code))
            })
        },
    )
    .await
}

/// 空跑的消息投递不写执行日志，避免每 10 秒产生一条无意义日志。
fn should_write_task_log(code: &str, result: &anyhow::Result<String>) -> bool {
    !matches!(
        (code, result),
        ("message_delivery_dispatch", Ok(message))
            if message == "dispatched 0 message delivery task(s)"
    )
}

/// 空跑且状态未变化时不回写 last_run_at / last_status：
/// 只保留最后一次真实执行（有投递、有错误或状态发生切换）的时间，避免每 10 秒产生一次无用 UPDATE。
fn should_update_task_state(
    code: &str,
    result: &anyhow::Result<String>,
    previous_status: Option<&str>,
) -> bool {
    should_write_task_log(code, result) || previous_status != Some("success")
}

/// 单次任务执行：分发内置动作 → 写执行日志 → 回写任务最近执行信息。
/// 所有错误吞入日志，绝不向调度循环冒泡 / panic。
pub async fn run_task(state: &AppState, code: &str) {
    let task = match TaskEntity::find()
        .filter(TaskColumn::Code.eq(code))
        .one(&state.public_db)
        .await
    {
        Ok(Some(t)) => t,
        Ok(None) => {
            tracing::warn!("scheduled task {code} not found in db, skip");
            return;
        }
        Err(e) => {
            tracing::warn!("scheduled task {code} lookup error: {e}");
            return;
        }
    };

    let started = Utc::now();
    let result = dispatch(state, code).await;
    let finished = Utc::now();
    let duration_ms = (finished - started).num_milliseconds();

    let should_log = should_write_task_log(code, &result);
    let should_update = should_update_task_state(code, &result, task.last_status.as_deref());
    let (status, message) = match result {
        Ok(out) => ("success".to_string(), out),
        Err(e) => ("failed".to_string(), format!("{e:#}")),
    };

    // 消息队列为空时不写执行日志，也不做分区检查；有实际投递或失败才落日志。
    if should_log {
        // 确保本次开始时间所在天的分区存在，避免无分区导致插入失败
        if let Err(e) = crate::shared::auto_schema::ensure_task_log_partition(
            &state.public_db,
            &started.naive_utc().date(),
        )
        .await
        {
            tracing::warn!("ensure task log partition failed: {e}");
        }

        let log = LogActiveModel {
            id: Set(crate::shared::idgen::next_id()),
            task_id: Set(task.id),
            task_code: Set(code.to_string()),
            status: Set(status.clone()),
            started_at: Set(started.naive_utc()),
            finished_at: Set(Some(finished.naive_utc())),
            duration_ms: Set(duration_ms),
            message: Set(message),
        };
        if let Err(e) = log.insert(&state.public_db).await {
            tracing::warn!("write scheduled task log for {code} failed: {e}");
            // 分区可能被外部删除；清缓存，下一轮重新检查并自愈。
            crate::shared::auto_schema::invalidate_task_log_partition_cache().await;
        }
    }

    if should_update {
        let mut tam: TaskActiveModel = task.into();
        tam.last_run_at = Set(Some(started.naive_utc()));
        tam.last_status = Set(Some(status));
        if let Err(e) = tam.update(&state.public_db).await {
            tracing::warn!("update scheduled task {code} last_run failed: {e}");
        }
    }
}

/// 内置动作分发：新增任务类型在此加一个分支。
async fn dispatch(state: &AppState, code: &str) -> anyhow::Result<String> {
    match code {
        "heartbeat" => Ok(format!("heartbeat at {}", Utc::now().to_rfc3339())),
        // 旧 code 保留为别名：历史库里已种下的任务行继续可用，走到与 log_partition_maintain 相同的通用实现。
        "task_log_maintain" => log_partition_maintain(state).await,
        "log_partition_maintain" => log_partition_maintain(state).await,
        "file_upload_cleanup" => {
            let cleaned = crate::shared::storage::service::cleanup_expired(state)
                .await
                .map_err(|error| anyhow::anyhow!(error))?;
            Ok(format!("cleaned {cleaned} expired upload(s)"))
        }
        // 软删除保留 30 天，之后物理回收，避免 files 表被看不见的行拖慢。
        "file_deleted_purge" => {
            let removed = crate::shared::storage::service::purge_deleted(state, 30)
                .await
                .map_err(|error| anyhow::anyhow!(error))?;
            Ok(format!("purged {removed} deleted file row(s)"))
        }
        "message_delivery_dispatch" => {
            let dispatched = crate::shared::message::worker::drain(state)
                .await
                .map_err(|error| anyhow::anyhow!(error))?;
            Ok(format!("dispatched {dispatched} message delivery task(s)"))
        }
        other => Err(anyhow::anyhow!("unknown builtin task code: {other}")),
    }
}

/// 按实体元数据维护全部分区表。
async fn log_partition_maintain(state: &AppState) -> anyhow::Result<String> {
    crate::shared::auto_schema::maintain_all_table_partitions(&state.public_db).await
}

/// 供 handler 计算列表 next_run 用（字符串形式，RFC3339 / None）
pub fn next_run_str(expr: &str) -> Option<String> {
    next_run(expr).map(|t| t.to_rfc3339())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(name: &str) -> String {
        format!("scheduler-test-{name}-{}", Uuid::new_v4())
    }

    async fn registered(code: &str) -> Option<Uuid> {
        JOBS.get_or_init(|| RwLock::new(HashMap::new()))
            .read()
            .await
            .get(code)
            .copied()
    }

    #[test]
    fn idle_message_dispatch_does_not_write_task_log() {
        let result = Ok("dispatched 0 message delivery task(s)".to_string());
        assert!(!should_write_task_log("message_delivery_dispatch", &result));
    }

    #[test]
    fn non_empty_message_dispatch_writes_task_log() {
        let result = Ok("dispatched 2 message delivery task(s)".to_string());
        assert!(should_write_task_log("message_delivery_dispatch", &result));
    }

    #[test]
    fn failed_message_dispatch_writes_task_log() {
        let result = Err(anyhow::anyhow!("worker unavailable"));
        assert!(should_write_task_log("message_delivery_dispatch", &result));
    }

    #[test]
    fn other_builtin_jobs_still_write_task_log() {
        let result = Ok("heartbeat at now".to_string());
        assert!(should_write_task_log("heartbeat", &result));
    }

    #[test]
    fn idle_unchanged_dispatch_does_not_update_task_state() {
        let result = Ok("dispatched 0 message delivery task(s)".to_string());
        assert!(!should_update_task_state(
            "message_delivery_dispatch",
            &result,
            Some("success")
        ));
    }

    #[test]
    fn idle_dispatch_updates_state_after_failure() {
        let result = Ok("dispatched 0 message delivery task(s)".to_string());
        assert!(should_update_task_state(
            "message_delivery_dispatch",
            &result,
            Some("failed")
        ));
        assert!(should_update_task_state(
            "message_delivery_dispatch",
            &result,
            None
        ));
    }

    #[test]
    fn actual_dispatch_and_failure_update_task_state() {
        let dispatched = Ok("dispatched 2 message delivery task(s)".to_string());
        assert!(should_update_task_state(
            "message_delivery_dispatch",
            &dispatched,
            Some("success")
        ));
        let failed = Err(anyhow::anyhow!("worker unavailable"));
        assert!(should_update_task_state(
            "message_delivery_dispatch",
            &failed,
            Some("success")
        ));
    }

    #[tokio::test]
    async fn failed_old_job_removal_cleans_replacement_and_restores_mapping() {
        let code = code("replacement-rollback");
        let old = Uuid::new_v4();
        let new = Uuid::new_v4();
        JOBS.get_or_init(|| RwLock::new(HashMap::new()))
            .write()
            .await
            .insert(code.clone(), old);
        let removed = std::sync::Mutex::new(Vec::new());

        let result = replace_registered_job(
            &code,
            Some(old),
            || async move { Ok(new) },
            |id| {
                removed.lock().unwrap().push(id);
                async move {
                    if id == old {
                        Err(AppError::internal("forced old job removal failure"))
                    } else {
                        Ok(())
                    }
                }
            },
        )
        .await;

        assert!(result.is_err());
        assert_eq!(*removed.lock().unwrap(), vec![old, new]);
        assert_eq!(registered(&code).await, Some(old));
    }

    #[tokio::test]
    async fn failed_disable_keeps_the_original_job_mapping() {
        let code = code("disable-rollback");
        let old = Uuid::new_v4();
        JOBS.get_or_init(|| RwLock::new(HashMap::new()))
            .write()
            .await
            .insert(code.clone(), old);

        let result = remove_registered_job(&code, old, |_| async {
            Err(AppError::internal("forced disable failure"))
        })
        .await;

        assert!(result.is_err());
        assert_eq!(registered(&code).await, Some(old));
    }

    #[tokio::test]
    async fn successful_replacement_updates_the_job_mapping() {
        let code = code("replacement-success");
        let old = Uuid::new_v4();
        let new = Uuid::new_v4();
        JOBS.get_or_init(|| RwLock::new(HashMap::new()))
            .write()
            .await
            .insert(code.clone(), old);

        replace_registered_job(
            &code,
            Some(old),
            || async move { Ok(new) },
            |id| async move {
                assert_eq!(id, old);
                Ok(())
            },
        )
        .await
        .unwrap();

        assert_eq!(registered(&code).await, Some(new));
    }
}
