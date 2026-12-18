//! 消息投递 worker：由调度器 `message_delivery_dispatch` 每 10 秒调用一次 [`drain`]。
//!
//! 流程：`SKIP LOCKED` 抢占待投递任务 → 解密渠道配置快照 → 调用 provider →
//! 写投递日志 → 成功置 `success`，失败按指数退避置 `retry`，超过上限置 `failed`，
//! 配置缺失置 `skipped`。单 schema 平台端实现，全部读写 `public` schema。

use crate::shared::crypto;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::idgen;
use crate::shared::message::provider::{self, ProviderSendResult, RecipientContact};
use crate::shared::message::template;
use crate::shared::settings;
use chrono::NaiveDateTime;
use sea_orm::{ConnectionTrait, DatabaseBackend, FromQueryResult, Statement, Value};
use serde_json::Value as JsonValue;

/// 单批抢占任务数。
const BATCH_SIZE: i64 = 50;
/// 最大尝试次数（含首次）。
const MAX_ATTEMPTS: i32 = 5;
/// 租约时长（秒），崩溃后可被重新抢占。
const LEASE_SECONDS: i64 = 30;

/// 指数退避：第 n 次失败后等待 `10s * 2^(n-1)`，上限 30 分钟（1800s）。
pub fn backoff_seconds(attempts_after_failure: i32) -> i64 {
    // 指数封顶 9（10 * 2^9 = 5120），再由 min 截到 1800，避免大数溢出。
    let exponent = attempts_after_failure.clamp(1, 10) as u32 - 1;
    (10_i64 * 2_i64.pow(exponent)).min(1800)
}

/// 抢占并处理一批到期任务，返回本次处理的任务数。
pub async fn drain(state: &AppState) -> AppResult<u64> {
    let claim_sql = r#"
        WITH claimed AS (
            SELECT id
            FROM public.message_delivery_tasks
            WHERE status IN ('pending', 'retry')
              AND (next_retry_at IS NULL OR next_retry_at <= now())
            ORDER BY created_at ASC
            LIMIT $1
            FOR UPDATE SKIP LOCKED
        )
        UPDATE public.message_delivery_tasks t
        SET status = 'sending',
            leased_until = now() + make_interval(secs => $2::float8),
            updated_at = now()
        FROM claimed c
        WHERE t.id = c.id
        RETURNING t.id, t.message_id, t.message_created_at, t.recipient_id, t.message_title,
                  t.channel, t.config_version, t.config_snapshot, t.variables, t.status,
                  t.attempts, t.next_retry_at, t.leased_until, t.last_error,
                  t.provider_message_id, t.sent_at, t.created_at, t.updated_at
    "#;
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            claim_sql,
            vec![
                Value::BigInt(Some(BATCH_SIZE)),
                Value::BigInt(Some(LEASE_SECONDS)),
            ],
        ))
        .await?;

    let mut processed = 0_u64;
    for row in &rows {
        let task = TaskRow::from_query_result(row, "")?;
        processed += 1;
        if let Err(error) = process_task(state, &task).await {
            tracing::error!(task_id = task.id, error = %error, "消息投递任务处理失败");
        }
    }
    Ok(processed)
}

#[allow(dead_code)]
#[derive(FromQueryResult)]
struct TaskRow {
    id: i64,
    message_id: i64,
    message_created_at: NaiveDateTime,
    recipient_id: i64,
    message_title: String,
    channel: String,
    config_version: String,
    config_snapshot: Option<JsonValue>,
    variables: JsonValue,
    status: String,
    attempts: i32,
    next_retry_at: Option<NaiveDateTime>,
    leased_until: Option<NaiveDateTime>,
    last_error: Option<String>,
    provider_message_id: String,
    sent_at: Option<NaiveDateTime>,
    created_at: NaiveDateTime,
    updated_at: NaiveDateTime,
}

#[derive(FromQueryResult)]
struct ContactRow {
    user_id: i64,
    user_name: String,
    username: String,
    phone: String,
    email: String,
    wecom_userid: String,
    dingtalk_userid: String,
    miniapp_openid: String,
}

async fn process_task(state: &AppState, task: &TaskRow) -> AppResult<()> {
    let contact = load_contact(state, task.recipient_id).await?;
    let Some(contact) = contact else {
        mark_failed(state, task, "收件人明细不存在", false).await?;
        return Ok(());
    };

    let channel_config = resolve_channel_config(state, task).await?;
    let Some(channel_config) = channel_config else {
        mark_skipped(state, task, "通道未配置或配置解密失败").await?;
        return Ok(());
    };

    let (raw_title, raw_content) = load_message_content(state, task).await;
    let raw_title = if raw_title.is_empty() {
        task.message_title.clone()
    } else {
        raw_title
    };
    // 按任务变量渲染标题/正文；未知变量保留原样，渲染失败不阻塞投递。
    let (title, content) = template::render_pair(&raw_title, &raw_content, &task.variables);

    let result = provider::send_channel(
        &task.channel,
        &channel_config,
        &contact,
        &title,
        &content,
        &task.variables,
    )
    .await;

    let attempt_no = task.attempts + 1;
    write_log(state, task, attempt_no, &result).await?;

    if result.success {
        mark_success(state, task, &result).await?;
    } else if attempt_no >= MAX_ATTEMPTS {
        mark_failed(state, task, &result.error_message, result.retryable).await?;
    } else {
        mark_retry(state, task, attempt_no, &result.error_message).await?;
    }
    Ok(())
}

async fn load_contact(state: &AppState, recipient_id: i64) -> AppResult<Option<RecipientContact>> {
    let sql = r#"
        SELECT user_id, user_name, username, phone, email, wecom_userid, dingtalk_userid, miniapp_openid
        FROM public.message_recipients
        WHERE id = $1
    "#;
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![Value::BigInt(Some(recipient_id))],
        ))
        .await?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let contact = ContactRow::from_query_result(row, "")?;
    Ok(Some(RecipientContact {
        user_id: contact.user_id,
        user_name: contact.user_name,
        username: contact.username,
        phone: contact.phone,
        email: contact.email,
        wecom_userid: contact.wecom_userid,
        dingtalk_userid: contact.dingtalk_userid,
        miniapp_openid: contact.miniapp_openid,
    }))
}

async fn load_message_content(state: &AppState, task: &TaskRow) -> (String, String) {
    let sql = "SELECT title, content FROM public.messages WHERE id = $1 AND created_at = $2";
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(task.message_id)),
                Value::ChronoDateTime(Some(task.message_created_at)),
            ],
        ))
        .await;
    match rows {
        Ok(rows) if !rows.is_empty() => {
            let row = &rows[0];
            let title: String = row.try_get("", "title").unwrap_or_default();
            let content: String = row.try_get("", "content").unwrap_or_default();
            (title, content)
        }
        _ => (String::new(), String::new()),
    }
}

/// 优先使用任务创建时加密的配置快照；缺失时回退读取当前 message-push 配置。
async fn resolve_channel_config(state: &AppState, task: &TaskRow) -> AppResult<Option<JsonValue>> {
    if let Some(snapshot) = task.config_snapshot.as_ref().and_then(JsonValue::as_str) {
        match crypto::decrypt(snapshot, &state.config.credential_encryption_key) {
            Ok(plaintext) => {
                let value: JsonValue = serde_json::from_str(&plaintext).map_err(|error| {
                    AppError::internal(format!("渠道配置快照解析失败：{error}"))
                })?;
                return Ok(Some(value));
            }
            Err(error) => {
                tracing::warn!(task_id = task.id, error = %error, "渠道配置快照解密失败，回退当前配置")
            }
        }
    }
    let view = match settings::get_effective_raw(&state.public_db, "message-push", None).await {
        Ok(view) => view,
        Err(AppError::NotFound(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let plain = crypto::decrypt_config(
        view.effective_config,
        &state.config.credential_encryption_key,
    )?;
    Ok(plain.get(&task.channel).cloned())
}

async fn write_log(
    state: &AppState,
    task: &TaskRow,
    attempt_no: i32,
    result: &ProviderSendResult,
) -> AppResult<()> {
    let sql = r#"
        INSERT INTO public.message_delivery_logs
            (id, task_id, task_created_at, message_id, channel, attempt_no, status,
             http_status, provider_message_id, error_code, error_message, duration_ms,
             request_preview, response_preview, created_at)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
    "#;
    let now = chrono::Utc::now().naive_utc();
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(idgen::next_id())),
                Value::BigInt(Some(task.id)),
                Value::ChronoDateTime(Some(task.created_at)),
                Value::BigInt(Some(task.message_id)),
                Value::String(Some(task.channel.clone())),
                Value::Int(Some(attempt_no)),
                Value::String(Some(
                    if result.success { "success" } else { "failed" }.to_string(),
                )),
                Value::Int(result.http_status.map(|code| code as i32)),
                Value::String(Some(result.provider_message_id.clone())),
                Value::String(Some(result.error_code.clone())),
                Value::String(Some(result.error_message.clone())),
                Value::BigInt(Some(result.duration_ms)),
                Value::String(Some(result.request_preview.clone())),
                Value::String(Some(result.response_preview.clone())),
                Value::ChronoDateTime(Some(now)),
            ],
        ))
        .await?;
    Ok(())
}

async fn mark_success(
    state: &AppState,
    task: &TaskRow,
    result: &ProviderSendResult,
) -> AppResult<()> {
    let sql = r#"
        UPDATE public.message_delivery_tasks
        SET status = 'success', sent_at = now(), provider_message_id = $2,
            last_error = NULL, attempts = attempts + 1, leased_until = NULL,
            next_retry_at = NULL, updated_at = now()
        WHERE id = $1
    "#;
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(task.id)),
                Value::String(Some(result.provider_message_id.clone())),
            ],
        ))
        .await?;
    Ok(())
}

async fn mark_retry(
    state: &AppState,
    task: &TaskRow,
    attempt_no: i32,
    error: &str,
) -> AppResult<()> {
    let delay = backoff_seconds(attempt_no);
    let sql = r#"
        UPDATE public.message_delivery_tasks
        SET status = 'retry', attempts = attempts + 1,
            next_retry_at = now() + make_interval(secs => $2::float8),
            leased_until = NULL, last_error = $3, updated_at = now()
        WHERE id = $1
    "#;
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(task.id)),
                Value::BigInt(Some(delay)),
                Value::String(Some(truncate(error, 2000))),
            ],
        ))
        .await?;
    Ok(())
}

async fn mark_failed(
    state: &AppState,
    task: &TaskRow,
    error: &str,
    _retryable: bool,
) -> AppResult<()> {
    let sql = r#"
        UPDATE public.message_delivery_tasks
        SET status = 'failed', attempts = attempts + 1, next_retry_at = NULL,
            leased_until = NULL, last_error = $2, updated_at = now()
        WHERE id = $1
    "#;
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(task.id)),
                Value::String(Some(truncate(error, 2000))),
            ],
        ))
        .await?;
    Ok(())
}

async fn mark_skipped(state: &AppState, task: &TaskRow, error: &str) -> AppResult<()> {
    let sql = r#"
        UPDATE public.message_delivery_tasks
        SET status = 'skipped', leased_until = NULL, last_error = $2, updated_at = now()
        WHERE id = $1
    "#;
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(task.id)),
                Value::String(Some(truncate(error, 2000))),
            ],
        ))
        .await?;
    Ok(())
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_string()
    } else {
        value.chars().take(max).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_is_exponential_and_capped() {
        assert_eq!(backoff_seconds(1), 10);
        assert_eq!(backoff_seconds(2), 20);
        assert_eq!(backoff_seconds(3), 40);
        assert_eq!(backoff_seconds(4), 80);
        assert_eq!(backoff_seconds(5), 160);
        assert_eq!(backoff_seconds(6), 320);
        assert_eq!(backoff_seconds(10), 1800);
    }
}
