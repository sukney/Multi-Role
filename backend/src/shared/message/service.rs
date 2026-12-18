//! 消息中心平台端业务服务：收件箱、公告发布 / 撤回、模板 CRUD、投递记录 / 重试、
//! 通道测试与 WS 票据。单 schema 平台端实现，全部读写 `public` schema。

use crate::shared::crypto;
use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::idgen;
use crate::shared::message::dto::*;
use crate::shared::message::models::{
    message, message_delivery_task, message_recipient, message_template,
};
use crate::shared::message::provider;
use crate::shared::message::realtime;
use crate::shared::message::template;
use crate::shared::query::page::Page;
use crate::shared::settings::{self, SaveSettingRequest, SettingScope};
use chrono::{NaiveDate, NaiveDateTime};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait, FromQueryResult,
    QueryFilter, QueryOrder, Set, Statement, Value,
};
use serde::Serialize;
use serde_json::{json, Value as JsonValue};
use utoipa::ToSchema;

// ============================================================================
// 收件人解析与去重
// ============================================================================

/// 解析后的收件人快照（写入 `message_recipients`）。
#[derive(Debug, Clone, Default)]
pub struct RecipientSnapshot {
    pub user_id: i64,
    pub user_name: String,
    pub username: String,
    pub phone: String,
    pub email: String,
    pub wecom_userid: String,
    pub dingtalk_userid: String,
    pub miniapp_openid: String,
    /// platform / app / enterprise_account
    pub recipient_type: String,
}

/// 按 (主体类型, user_id) 去重，保留首次出现的快照（同一主体被多个角色 / 部门 / 目标命中只发一条）。
pub fn dedupe_snapshots(mut users: Vec<RecipientSnapshot>) -> Vec<RecipientSnapshot> {
    let mut seen = std::collections::HashSet::new();
    users.retain(|user| seen.insert((user.recipient_type.clone(), user.user_id)));
    users
}

#[derive(FromQueryResult)]
struct UserRow {
    id: i64,
    username: String,
    name: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    miniapp_openid: Option<String>,
}

impl UserRow {
    fn into_snapshot(self) -> RecipientSnapshot {
        RecipientSnapshot {
            user_id: self.id,
            user_name: self.name.unwrap_or_default(),
            username: self.username,
            phone: self.phone.unwrap_or_default(),
            email: self.email.unwrap_or_default(),
            wecom_userid: String::new(),
            dingtalk_userid: String::new(),
            miniapp_openid: self.miniapp_openid.unwrap_or_default(),
            recipient_type: "platform".to_string(),
        }
    }
}

/// 按选择器解析收件人：all / role / org / users。
pub async fn resolve_recipients(
    state: &AppState,
    selector: &RecipientSelector,
) -> AppResult<Vec<RecipientSnapshot>> {
    // 跨体系 targets（平台用户 / 小程序账号 / 企业资金账户）优先。
    if selector.has_targets() {
        return resolve_targets(state, &selector.targets).await;
    }
    let kind = selector.kind();
    let mut users = match kind {
        "all" => {
            let sql = "SELECT id, username, name, phone, email, miniapp_openid FROM public.platform_users WHERE enabled = true";
            query_users(state, sql, vec![]).await?
        }
        "role" => {
            if selector.ids.is_empty() {
                return Err(AppError::Validation("角色选择器缺少角色 ID".into()));
            }
            let placeholders = in_placeholders(1, selector.ids.len());
            let sql = format!(
                "SELECT DISTINCT u.id, u.username, u.name, u.phone, u.email, u.miniapp_openid \
                 FROM public.platform_users u \
                 JOIN public.user_roles ur ON ur.user_id = u.id \
                 WHERE u.enabled = true AND ur.role_id IN ({placeholders})"
            );
            let params = selector
                .ids
                .iter()
                .map(|id| Value::BigInt(Some(*id)))
                .collect();
            query_users(state, &sql, params).await?
        }
        "org" => {
            if selector.ids.is_empty() {
                return Err(AppError::Validation("部门选择器缺少部门 ID".into()));
            }
            let org_ids = if selector.include_children {
                expand_org_descendants(state, &selector.ids).await?
            } else {
                selector.ids.clone()
            };
            if org_ids.is_empty() {
                return Ok(Vec::new());
            }
            let placeholders = in_placeholders(1, org_ids.len());
            let sql = format!(
                "SELECT id, username, name, phone, email, miniapp_openid FROM public.platform_users \
                 WHERE enabled = true AND org_id IN ({placeholders})"
            );
            let params = org_ids.iter().map(|id| Value::BigInt(Some(*id))).collect();
            query_users(state, &sql, params).await?
        }
        "users" => {
            if selector.ids.is_empty() {
                return Err(AppError::Validation("用户选择器缺少用户 ID".into()));
            }
            let placeholders = in_placeholders(1, selector.ids.len());
            let sql = format!(
                "SELECT id, username, name, phone, email, miniapp_openid FROM public.platform_users \
                 WHERE enabled = true AND id IN ({placeholders})"
            );
            let params = selector
                .ids
                .iter()
                .map(|id| Value::BigInt(Some(*id)))
                .collect();
            query_users(state, &sql, params).await?
        }
        other => return Err(AppError::Validation(format!("不支持的收件人类型：{other}"))),
    };
    users = dedupe_snapshots(users);
    Ok(users)
}

async fn query_users(
    state: &AppState,
    sql: &str,
    params: Vec<Value>,
) -> AppResult<Vec<RecipientSnapshot>> {
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            params,
        ))
        .await?;
    let mut users = Vec::with_capacity(rows.len());
    for row in &rows {
        users.push(UserRow::from_query_result(row, "")?.into_snapshot());
    }
    Ok(users)
}

/// targets 解析：框架内置只支持平台后台用户（`recipient_type = "platform"`）。
///
/// 业务侧如需把消息推给自有账号体系（司机、企业账户等），在自己的模块里扩展这里的分支，
/// 或直接调用 `send_to_users` 传入已经解析好的收件人快照。
async fn resolve_targets(
    state: &AppState,
    targets: &[RecipientTarget],
) -> AppResult<Vec<RecipientSnapshot>> {
    let mut merged = Vec::new();
    for target in targets {
        if target.ids.is_empty() {
            continue;
        }
        let placeholders = in_placeholders(1, target.ids.len());
        let params = target
            .ids
            .iter()
            .map(|id| Value::BigInt(Some(*id)))
            .collect();
        let mut part = match target.user_type.as_str() {
            "platform" => {
                let sql = format!(
                    "SELECT id, username, name, phone, email, miniapp_openid FROM public.platform_users \
                     WHERE enabled = true AND id IN ({placeholders})"
                );
                query_users(state, &sql, params).await?
            }
            other => {
                return Err(AppError::Validation(format!("不支持的收件人主体类型：{other}")));
            }
        };
        merged.append(&mut part);
    }
    Ok(dedupe_snapshots(merged))
}

fn in_placeholders(start: usize, count: usize) -> String {
    (start..start + count)
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// 展开部门及其全部子部门 ID（含传入的根部门）。
async fn expand_org_descendants(state: &AppState, roots: &[i64]) -> AppResult<Vec<i64>> {
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT id, parent_id FROM public.orgs",
            vec![],
        ))
        .await?;
    let mut children: std::collections::HashMap<i64, Vec<i64>> = std::collections::HashMap::new();
    for row in &rows {
        let id: i64 = row.try_get("", "id")?;
        let parent_id: Option<i64> = row.try_get("", "parent_id")?;
        if let Some(parent) = parent_id {
            children.entry(parent).or_default().push(id);
        }
    }
    let mut result = Vec::new();
    let mut stack = roots.to_vec();
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        result.push(id);
        if let Some(kids) = children.get(&id) {
            stack.extend(kids.iter().copied());
        }
    }
    Ok(result)
}

// ============================================================================
// 收件箱
// ============================================================================

#[derive(FromQueryResult)]
struct InboxRow {
    id: i64,
    category: String,
    level: String,
    title: String,
    content: String,
    source_type: String,
    biz_type: String,
    biz_id: String,
    jump_url: String,
    sender_name: String,
    status: String,
    read_at: Option<NaiveDateTime>,
    hidden_at: Option<NaiveDateTime>,
    created_at: NaiveDateTime,
    published_at: Option<NaiveDateTime>,
}

impl InboxRow {
    fn into_view(self) -> MessageView {
        MessageView {
            id: self.id,
            category: self.category,
            level: self.level,
            title: self.title,
            content: self.content,
            source_type: self.source_type,
            biz_type: self.biz_type,
            biz_id: self.biz_id,
            jump_url: self.jump_url,
            sender_name: self.sender_name,
            status: self.status,
            read_at: self.read_at,
            hidden_at: self.hidden_at,
            created_at: self.created_at,
            published_at: self.published_at,
        }
    }
}

fn inbox_where(user_id: i64, query: &MessageListQuery) -> (String, Vec<Value>) {
    let mut where_sql = String::from(
        " FROM public.message_recipients r \
         JOIN public.messages m ON m.id = r.message_id AND m.created_at = r.message_created_at \
         WHERE r.user_id = $1 AND r.revoked_at IS NULL AND r.hidden_at IS NULL \
         AND (m.expires_at IS NULL OR m.expires_at > now()) ",
    );
    let mut params: Vec<Value> = vec![Value::BigInt(Some(user_id))];
    if let Some(read_status) = query.read_status() {
        if read_status == "unread" {
            where_sql.push_str(" AND r.read_at IS NULL ");
        } else {
            where_sql.push_str(" AND r.read_at IS NOT NULL ");
        }
    }
    if let Some(category) = query.category_trimmed() {
        params.push(Value::String(Some(category.to_string())));
        where_sql.push_str(&format!(" AND m.category = ${} ", params.len()));
    }
    if let Some(keyword) = query.keyword_trimmed() {
        params.push(Value::String(Some(format!("%{keyword}%"))));
        where_sql.push_str(&format!(
            " AND (m.title ILIKE ${} OR m.content ILIKE ${}) ",
            params.len(),
            params.len()
        ));
    }
    if let Some(start) = query
        .created_at_start
        .as_deref()
        .and_then(|s| parse_datetime(s).ok())
    {
        params.push(Value::ChronoDateTime(Some(start)));
        where_sql.push_str(&format!(" AND r.created_at >= ${} ", params.len()));
    }
    if let Some(end) = query
        .created_at_end
        .as_deref()
        .and_then(|s| parse_datetime(s).ok())
    {
        params.push(Value::ChronoDateTime(Some(end)));
        where_sql.push_str(&format!(" AND r.created_at <= ${} ", params.len()));
    }
    (where_sql, params)
}

/// 收件箱排序白名单：仅允许映射到固定列，杜绝 SQL 注入；默认按创建时间倒序。
fn inbox_order_by(query: &MessageListQuery) -> String {
    let column = match query.sort_by.as_deref().map(str::trim) {
        Some("title") => "m.title",
        Some("level") => "m.level",
        Some("publishedAt") | Some("published_at") => "m.published_at",
        Some("createdAt") | Some("created_at") | None => "m.created_at",
        Some(_) => "m.created_at",
    };
    let direction = match query
        .sort_order
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("asc") => "ASC",
        _ => "DESC",
    };
    format!("ORDER BY {column} {direction}, r.id DESC")
}

pub async fn list_inbox(
    state: &AppState,
    user_id: i64,
    query: &MessageListQuery,
) -> AppResult<Page<MessageView>> {
    let (where_sql, mut params) = inbox_where(user_id, query);
    let order_by = inbox_order_by(query);
    let count_sql = format!("SELECT COUNT(*)::bigint {where_sql}");
    let count_rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            count_sql,
            params.clone(),
        ))
        .await?;
    let total: i64 = count_rows
        .first()
        .map(|row| row.try_get("", "count"))
        .transpose()?
        .unwrap_or(0);

    let page = query.page();
    let page_size = query.page_size();
    let offset = (page - 1) * page_size;
    params.push(Value::BigInt(Some(page_size as i64)));
    params.push(Value::BigInt(Some(offset as i64)));
    let data_sql = format!(
        "SELECT m.id, m.category, m.level, m.title, m.content, m.source_type, m.biz_type, m.biz_id, \
         m.jump_url, m.sender_name, m.status, r.read_at, r.hidden_at, m.created_at, m.published_at \
         {where_sql} {order_by} LIMIT ${} OFFSET ${}",
        params.len() - 1,
        params.len(),
    );
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            data_sql,
            params,
        ))
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(InboxRow::from_query_result(row, "")?.into_view());
    }
    Ok(Page::new(items, total as u64))
}

pub async fn unread_count(state: &AppState, user_id: i64) -> AppResult<i64> {
    let sql = r#"
        SELECT COUNT(*)::bigint AS count
        FROM public.message_recipients r
        JOIN public.messages m ON m.id = r.message_id AND m.created_at = r.message_created_at
        WHERE r.user_id = $1 AND r.read_at IS NULL AND r.revoked_at IS NULL AND r.hidden_at IS NULL
          AND (m.expires_at IS NULL OR m.expires_at > now())
    "#;
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![Value::BigInt(Some(user_id))],
        ))
        .await?;
    Ok(rows
        .first()
        .map(|row| row.try_get::<i64>("", "count"))
        .transpose()?
        .unwrap_or(0))
}

pub async fn get_inbox_message(
    state: &AppState,
    user_id: i64,
    message_id: i64,
) -> AppResult<MessageView> {
    let sql = r#"
        SELECT m.id, m.category, m.level, m.title, m.content, m.source_type, m.biz_type, m.biz_id,
               m.jump_url, m.sender_name, m.status, r.read_at, r.hidden_at, m.created_at, m.published_at
        FROM public.message_recipients r
        JOIN public.messages m ON m.id = r.message_id AND m.created_at = r.message_created_at
        WHERE r.message_id = $1 AND r.user_id = $2 AND r.revoked_at IS NULL AND r.hidden_at IS NULL
    "#;
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            vec![
                Value::BigInt(Some(message_id)),
                Value::BigInt(Some(user_id)),
            ],
        ))
        .await?;
    let row = rows
        .first()
        .ok_or_else(|| AppError::NotFound("消息不存在或已删除".into()))?;
    let view = InboxRow::from_query_result(row, "")?.into_view();

    // 详情自动标记已读。
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "UPDATE public.message_recipients SET read_at = COALESCE(read_at, now()) WHERE message_id = $1 AND user_id = $2 AND read_at IS NULL",
            vec![Value::BigInt(Some(message_id)), Value::BigInt(Some(user_id))],
        ))
        .await?;
    Ok(view)
}

pub async fn mark_read(state: &AppState, user_id: i64, message_id: i64) -> AppResult<()> {
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "UPDATE public.message_recipients SET read_at = COALESCE(read_at, now()) WHERE message_id = $1 AND user_id = $2 AND read_at IS NULL",
            vec![Value::BigInt(Some(message_id)), Value::BigInt(Some(user_id))],
        ))
        .await?;
    let count = unread_count(state, user_id).await?;
    realtime::hub().publish(user_id, &realtime::message_read_frame(message_id, count));
    Ok(())
}

pub async fn mark_all_read(
    state: &AppState,
    user_id: i64,
    request: &ReadAllRequest,
) -> AppResult<u64> {
    let mut sql = String::from(
        "UPDATE public.message_recipients SET read_at = now() \
         WHERE user_id = $1 AND read_at IS NULL AND revoked_at IS NULL AND hidden_at IS NULL ",
    );
    let mut params: Vec<Value> = vec![Value::BigInt(Some(user_id))];
    if let Some(start) = request
        .created_at_start
        .as_deref()
        .and_then(|s| parse_datetime(s).ok())
    {
        params.push(Value::ChronoDateTime(Some(start)));
        sql.push_str(&format!(" AND created_at >= ${} ", params.len()));
    }
    if let Some(end) = request
        .created_at_end
        .as_deref()
        .and_then(|s| parse_datetime(s).ok())
    {
        params.push(Value::ChronoDateTime(Some(end)));
        sql.push_str(&format!(" AND created_at <= ${} ", params.len()));
    }
    let result = state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            &sql,
            params,
        ))
        .await?;
    let affected = result.rows_affected();
    realtime::hub().publish(user_id, &realtime::message_read_all_frame(0));
    Ok(affected)
}

pub async fn hide_message(state: &AppState, user_id: i64, message_id: i64) -> AppResult<()> {
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "UPDATE public.message_recipients SET hidden_at = now() WHERE message_id = $1 AND user_id = $2 AND hidden_at IS NULL",
            vec![Value::BigInt(Some(message_id)), Value::BigInt(Some(user_id))],
        ))
        .await?;
    Ok(())
}

// ============================================================================
// 公告发布 / 撤回
// ============================================================================

/// 公告收件人选项（供前端多选）。框架内置只有平台后台用户。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipientOption {
    #[serde(with = "crate::shared::id_json")]
    pub id: i64,
    pub name: String,
    pub phone: String,
    /// 是否已绑定小程序 openid（决定能否发订阅消息）。
    pub openid_bound: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecipientOptionsView {
    pub platform: Vec<RecipientOption>,
}

/// 聚合可选收件主体：平台后台用户。
///
/// 业务模块有自己的账号体系时，可以在这里追加一组选项，并在 `resolve_targets` 里补对应分支。
pub async fn list_recipient_options(state: &AppState) -> AppResult<RecipientOptionsView> {
    let db = &state.public_db;

    let platform_rows = db
        .query_all_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT id, COALESCE(NULLIF(name, ''), username) AS name, phone, miniapp_openid \
             FROM public.platform_users WHERE enabled = true ORDER BY id LIMIT 1000"
                .to_string(),
        ))
        .await?;
    let platform = platform_rows
        .iter()
        .filter_map(|row| {
            let id: i64 = row.try_get("", "id").ok()?;
            let name: String = row.try_get("", "name").unwrap_or_default();
            let phone: String = row
                .try_get::<Option<String>>("", "phone")
                .ok()
                .flatten()
                .unwrap_or_default();
            let openid: String = row
                .try_get::<Option<String>>("", "miniapp_openid")
                .ok()
                .flatten()
                .unwrap_or_default();
            Some(RecipientOption {
                id,
                name,
                phone,
                openid_bound: !openid.is_empty(),
            })
        })
        .collect();

    Ok(RecipientOptionsView { platform })
}

pub async fn publish_announcement(
    state: &AppState,
    actor_id: i64,
    actor_name: &str,
    request: &AnnouncementRequest,
) -> AppResult<PublishResult> {
    let recipients = resolve_recipients(state, &request.recipient).await?;
    if recipients.is_empty() {
        return Err(AppError::Validation("收件人解析结果为空".into()));
    }
    let now = chrono::Utc::now().naive_utc();
    let expires_at = request
        .expires_at
        .as_deref()
        .map(parse_datetime)
        .transpose()?;
    // 先读取推送配置：配置读取失败时不应留下只写了一半的消息与收件人。
    let push_config = load_decrypted_push_config(state).await?;
    let message_id = idgen::next_id();
    let variables = request
        .variables
        .clone()
        .filter(|value| value.is_object())
        .unwrap_or_else(|| json!({}));
    let category = request
        .category
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("announcement")
        .to_string();
    let jump_url = request
        .jump_url
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    // 模板占位符在入库前渲染，收件箱与外部渠道看到的都是最终文案。
    let (title, content) = template::render_pair(&request.title, &request.content, &variables);

    let message_model = message::ActiveModel {
        id: Set(message_id),
        category: Set(category.clone()),
        level: Set(request.level.clone()),
        title: Set(title.clone()),
        content: Set(content),
        source_type: Set("manual".to_string()),
        source_code: Set(String::new()),
        biz_type: Set(String::new()),
        biz_id: Set(String::new()),
        jump_url: Set(jump_url),
        sender_id: Set(Some(actor_id)),
        sender_name: Set(actor_name.to_string()),
        status: Set("published".to_string()),
        published_at: Set(Some(now)),
        expires_at: Set(expires_at),
        created_at: Set(now),
        updated_at: Set(now),
    };
    message_model.insert(&state.public_db).await?;

    let mut recipient_ids = Vec::with_capacity(recipients.len());
    for user in &recipients {
        let recipient_id = idgen::next_id();
        recipient_ids.push(recipient_id);
        message_recipient::ActiveModel {
            id: Set(recipient_id),
            message_id: Set(message_id),
            message_created_at: Set(now),
            user_id: Set(user.user_id),
            user_name: Set(user.user_name.clone()),
            username: Set(user.username.clone()),
            phone: Set(user.phone.clone()),
            email: Set(user.email.clone()),
            wecom_userid: Set(user.wecom_userid.clone()),
            dingtalk_userid: Set(user.dingtalk_userid.clone()),
            miniapp_openid: Set(user.miniapp_openid.clone()),
            recipient_type: Set(user.recipient_type.clone()),
            read_at: Set(None),
            revoked_at: Set(None),
            hidden_at: Set(None),
            created_at: Set(now),
        }
        .insert(&state.public_db)
        .await?;
    }

    // 非 inapp 渠道建投递任务（配置缺失 / 禁用则直接 skipped，便于投递记录可见）。
    let config_version = push_config
        .as_ref()
        .map(crypto::version)
        .unwrap_or_default();
    let key = &state.config.credential_encryption_key;
    let mut delivery_count = 0_u64;
    for channel in request.channels.iter().filter(|c| *c != "inapp") {
        let channel_config = push_config.as_ref().and_then(|config| config.get(channel));
        let enabled = channel_config
            .and_then(|cfg| cfg.get("enabled"))
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        // 小程序渠道：发布时按所选模板 code 把对应模板字段裁剪/提升到通道配置顶层，
        // 使加密快照固化本次模板，worker 解密后现有 send_miniapp 直接可用。
        let effective_config: Option<JsonValue> = if channel == "miniapp" {
            match request.miniapp_template_code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                Some(code) => {
                    let cfg = channel_config.ok_or_else(|| {
                        AppError::Validation("小程序通道未配置，无法选择订阅模板".into())
                    })?;
                    let effective = apply_miniapp_template_code(cfg, code).ok_or_else(|| {
                        AppError::Validation(format!(
                            "未找到小程序订阅模板「{code}」，请先在消息推送设置中配置并启用"
                        ))
                    })?;
                    Some(effective)
                }
                None => channel_config.cloned(),
            }
        } else {
            channel_config.cloned()
        };
        let snapshot = if enabled {
            if let Some(cfg) = &effective_config {
                Some(JsonValue::String(crypto::encrypt(&cfg.to_string(), key)?))
            } else {
                None
            }
        } else {
            None
        };
        let status = if enabled && snapshot.is_some() {
            "pending"
        } else {
            "skipped"
        };
        let last_error = if status == "skipped" {
            Some("通道未配置或未启用".to_string())
        } else {
            None
        };
        for recipient_id in &recipient_ids {
            message_delivery_task::ActiveModel {
                id: Set(idgen::next_id()),
                message_id: Set(message_id),
                message_created_at: Set(now),
                recipient_id: Set(*recipient_id),
                message_title: Set(title.clone()),
                channel: Set(channel.clone()),
                config_version: Set(config_version.clone()),
                config_snapshot: Set(snapshot.clone()),
                variables: Set(variables.clone()),
                status: Set(status.to_string()),
                attempts: Set(0),
                next_retry_at: Set(None),
                leased_until: Set(None),
                last_error: Set(last_error.clone()),
                provider_message_id: Set(String::new()),
                sent_at: Set(None),
                created_at: Set(now),
                updated_at: Set(now),
            }
            .insert(&state.public_db)
            .await?;
            delivery_count += 1;
        }
    }

    // 在线推送 message.created（best-effort）。
    for user in &recipients {
        let unread = unread_count(state, user.user_id).await.unwrap_or(0);
        realtime::hub().publish(
            user.user_id,
            &realtime::message_created_frame(
                message_id,
                &title,
                &request.level,
                &category,
                now,
                unread,
            ),
        );
    }

    Ok(PublishResult {
        message_id,
        recipient_count: recipients.len() as u64,
        delivery_count,
        created_at: now,
    })
}

pub async fn revoke_announcement(state: &AppState, message_id: i64) -> AppResult<()> {
    let message = message::Entity::find_by_id(message_id)
        .one(&state.public_db)
        .await?
        .ok_or_else(|| AppError::NotFound("消息不存在".into()))?;
    if message.status == "revoked" {
        return Ok(());
    }
    let now = chrono::Utc::now().naive_utc();
    let mut active: message::ActiveModel = message.into();
    active.status = Set("revoked".to_string());
    active.updated_at = Set(now);
    active.update(&state.public_db).await?;

    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT user_id FROM public.message_recipients WHERE message_id = $1 AND revoked_at IS NULL",
            vec![Value::BigInt(Some(message_id))],
        ))
        .await?;
    let mut user_ids = Vec::new();
    for row in &rows {
        user_ids.push(row.try_get::<i64>("", "user_id")?);
    }
    state
        .public_db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "UPDATE public.message_recipients SET revoked_at = now() WHERE message_id = $1 AND revoked_at IS NULL",
            vec![Value::BigInt(Some(message_id))],
        ))
        .await?;
    for user_id in user_ids {
        realtime::hub().publish(user_id, &realtime::message_revoked_frame(message_id));
    }
    Ok(())
}

// ============================================================================
// 模板 CRUD
// ============================================================================

pub async fn list_templates(state: &AppState) -> AppResult<Vec<TemplateView>> {
    let models = message_template::Entity::find()
        .order_by_desc(message_template::Column::CreatedAt)
        .all(&state.public_db)
        .await?;
    Ok(models.into_iter().map(template_to_view).collect())
}

pub async fn create_template(
    state: &AppState,
    request: &TemplateRequest,
) -> AppResult<TemplateView> {
    let existing = message_template::Entity::find()
        .filter(message_template::Column::Code.eq(request.code.trim()))
        .one(&state.public_db)
        .await?;
    if existing.is_some() {
        return Err(AppError::Validation(format!(
            "模板编码已存在：{}",
            request.code
        )));
    }
    let now = chrono::Utc::now().naive_utc();
    let model = message_template::ActiveModel {
        id: Set(idgen::next_id()),
        code: Set(request.code.trim().to_string()),
        name: Set(request.name.trim().to_string()),
        category: Set(request.category.clone().unwrap_or_default()),
        title_template: Set(request.title_template.clone()),
        content_template: Set(request.content_template.clone()),
        default_channels: Set(JsonValue::Array(
            request
                .default_channels
                .iter()
                .map(|c| JsonValue::String(c.clone()))
                .collect(),
        )),
        enabled: Set(request.enabled.unwrap_or(true)),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let inserted = model.insert(&state.public_db).await?;
    Ok(template_to_view(inserted))
}

pub async fn update_template(
    state: &AppState,
    template_id: i64,
    request: &TemplateRequest,
) -> AppResult<TemplateView> {
    let model = message_template::Entity::find_by_id(template_id)
        .one(&state.public_db)
        .await?
        .ok_or_else(|| AppError::NotFound("模板不存在".into()))?;
    let now = chrono::Utc::now().naive_utc();
    let mut active: message_template::ActiveModel = model.into();
    active.code = Set(request.code.trim().to_string());
    active.name = Set(request.name.trim().to_string());
    active.category = Set(request.category.clone().unwrap_or_default());
    active.title_template = Set(request.title_template.clone());
    active.content_template = Set(request.content_template.clone());
    active.default_channels = Set(JsonValue::Array(
        request
            .default_channels
            .iter()
            .map(|c| JsonValue::String(c.clone()))
            .collect(),
    ));
    active.enabled = Set(request.enabled.unwrap_or(true));
    active.updated_at = Set(now);
    let updated = active.update(&state.public_db).await?;
    Ok(template_to_view(updated))
}

pub async fn delete_template(state: &AppState, template_id: i64) -> AppResult<()> {
    let result = message_template::Entity::delete_by_id(template_id)
        .exec(&state.public_db)
        .await?;
    if result.rows_affected == 0 {
        return Err(AppError::NotFound("模板不存在".into()));
    }
    Ok(())
}

fn template_to_view(model: message_template::Model) -> TemplateView {
    let channels = model
        .default_channels
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    TemplateView {
        id: model.id,
        code: model.code,
        name: model.name,
        category: model.category,
        title_template: model.title_template,
        content_template: model.content_template,
        default_channels: channels,
        enabled: model.enabled,
        created_at: model.created_at,
        updated_at: model.updated_at,
    }
}

// ============================================================================
// 投递记录 / 日志 / 重试
// ============================================================================

#[derive(FromQueryResult)]
struct DeliveryRow {
    id: i64,
    message_id: i64,
    recipient_id: i64,
    channel: String,
    status: String,
    attempts: i32,
    next_retry_at: Option<NaiveDateTime>,
    last_error: Option<String>,
    provider_message_id: String,
    sent_at: Option<NaiveDateTime>,
    created_at: NaiveDateTime,
    updated_at: NaiveDateTime,
    message_title: String,
}

impl DeliveryRow {
    fn into_view(self) -> DeliveryView {
        DeliveryView {
            id: self.id,
            message_id: self.message_id,
            recipient_id: self.recipient_id,
            channel: self.channel,
            status: self.status,
            attempts: self.attempts,
            next_retry_at: self.next_retry_at,
            last_error: self.last_error.unwrap_or_default(),
            provider_message_id: self.provider_message_id,
            sent_at: self.sent_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
            title: self.message_title,
        }
    }
}

pub async fn list_deliveries(
    state: &AppState,
    query: &DeliveryQuery,
) -> AppResult<Page<DeliveryView>> {
    let mut where_sql = String::from(" FROM public.message_delivery_tasks WHERE 1=1 ");
    let mut params: Vec<Value> = Vec::new();
    if let Some(status) = query.status_trimmed() {
        params.push(Value::String(Some(status.to_string())));
        where_sql.push_str(&format!(" AND status = ${} ", params.len()));
    }
    if let Some(channel) = query.channel_trimmed() {
        params.push(Value::String(Some(channel.to_string())));
        where_sql.push_str(&format!(" AND channel = ${} ", params.len()));
    }
    if let Some(keyword) = query.keyword_trimmed() {
        params.push(Value::String(Some(format!("%{keyword}%"))));
        where_sql.push_str(&format!(
            " AND (message_title ILIKE ${} OR provider_message_id ILIKE ${}) ",
            params.len(),
            params.len()
        ));
    }
    if let Some(start) = query
        .created_at_start
        .as_deref()
        .and_then(|s| parse_datetime(s).ok())
    {
        params.push(Value::ChronoDateTime(Some(start)));
        where_sql.push_str(&format!(" AND created_at >= ${} ", params.len()));
    }
    if let Some(end) = query
        .created_at_end
        .as_deref()
        .and_then(|s| parse_datetime(s).ok())
    {
        params.push(Value::ChronoDateTime(Some(end)));
        where_sql.push_str(&format!(" AND created_at <= ${} ", params.len()));
    }

    let count_sql = format!("SELECT COUNT(*)::bigint {where_sql}");
    let count_rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            count_sql,
            params.clone(),
        ))
        .await?;
    let total: i64 = count_rows
        .first()
        .map(|row| row.try_get("", "count"))
        .transpose()?
        .unwrap_or(0);

    let page = query.page();
    let page_size = query.page_size();
    let offset = (page - 1) * page_size;
    params.push(Value::BigInt(Some(page_size as i64)));
    params.push(Value::BigInt(Some(offset as i64)));
    let data_sql = format!(
        "SELECT id, message_id, recipient_id, channel, status, attempts, next_retry_at, last_error, \
         provider_message_id, sent_at, created_at, updated_at, message_title \
         {where_sql} ORDER BY created_at DESC, id DESC LIMIT ${} OFFSET ${}",
        params.len() - 1,
        params.len(),
    );
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            data_sql,
            params,
        ))
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(DeliveryRow::from_query_result(row, "")?.into_view());
    }
    Ok(Page::new(items, total as u64))
}

#[derive(FromQueryResult)]
struct LogRow {
    id: i64,
    attempt_no: i32,
    status: String,
    http_status: Option<i32>,
    provider_message_id: String,
    error_code: String,
    error_message: String,
    duration_ms: i64,
    request_preview: String,
    response_preview: String,
    created_at: NaiveDateTime,
}

impl LogRow {
    fn into_view(self) -> DeliveryLogView {
        DeliveryLogView {
            id: self.id,
            attempt_no: self.attempt_no,
            status: self.status,
            http_status: self.http_status,
            provider_message_id: self.provider_message_id,
            error_code: self.error_code,
            error_message: self.error_message,
            duration_ms: self.duration_ms,
            request_preview: self.request_preview,
            response_preview: self.response_preview,
            created_at: self.created_at,
        }
    }
}

pub async fn list_delivery_logs(state: &AppState, task_id: i64) -> AppResult<Vec<DeliveryLogView>> {
    let rows = state
        .public_db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT id, attempt_no, status, http_status, provider_message_id, error_code, error_message, \
             duration_ms, request_preview, response_preview, created_at \
             FROM public.message_delivery_logs WHERE task_id = $1 ORDER BY attempt_no DESC, created_at DESC",
            vec![Value::BigInt(Some(task_id))],
        ))
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(LogRow::from_query_result(row, "")?.into_view());
    }
    Ok(items)
}

pub async fn retry_delivery(state: &AppState, task_id: i64) -> AppResult<RetryResult> {
    let task = message_delivery_task::Entity::find_by_id(task_id)
        .one(&state.public_db)
        .await?
        .ok_or_else(|| AppError::NotFound("投递任务不存在".into()))?;
    let now = chrono::Utc::now().naive_utc();
    let mut active: message_delivery_task::ActiveModel = task.into();
    active.status = Set("retry".to_string());
    active.next_retry_at = Set(Some(now));
    active.leased_until = Set(None);
    active.last_error = Set(None);
    active.updated_at = Set(now);
    active.update(&state.public_db).await?;
    Ok(RetryResult {
        task_id,
        status: "retry".to_string(),
    })
}

// ============================================================================
// 通道测试
// ============================================================================

pub async fn test_push_channel(
    state: &AppState,
    channel: &str,
    request: &TestChannelRequest,
) -> AppResult<ChannelTestResult> {
    if !matches!(channel, "wecom" | "dingtalk" | "sms" | "miniapp") {
        return Err(AppError::Validation(format!("不支持的推送渠道：{channel}")));
    }
    let saved = load_decrypted_push_config(state).await?;
    let channel_config = match request.config.as_ref() {
        Some(config) => config.clone(),
        None => saved
            .as_ref()
            .and_then(|config| config.get(channel))
            .cloned()
            .ok_or_else(|| AppError::Validation(format!("渠道 {channel} 尚未配置")))?,
    };
    let recipient = request.recipient.as_deref();
    let result = provider::test_channel(channel, &channel_config, recipient).await;
    let tested_at = chrono::Utc::now().naive_utc();

    // 把测试结果回写到 message-push 配置的 _test 键（不覆盖密钥明文）。
    let result_message = if result.success {
        "通道连通正常".to_string()
    } else {
        result.error_message.clone()
    };
    if let Some(mut config) = saved {
        let test_entry = json!({
            "testedAt": tested_at,
            "status": if result.success { "success" } else { "failed" },
            "message": result_message,
        });
        if let Some(object) = config.as_object_mut() {
            let tests = object.entry("_test").or_insert_with(|| json!({}));
            if let Some(tests_object) = tests.as_object_mut() {
                tests_object.insert(channel.to_string(), test_entry);
            }
        }
        settings::save(
            state,
            "message-push",
            SettingScope::Global,
            None,
            SaveSettingRequest { config },
        )
        .await?;
    }

    Ok(ChannelTestResult {
        channel: channel.to_string(),
        success: result.success,
        message: result_message,
        tested_at,
    })
}

/// 读取并解密 message-push 全局配置；未配置时返回 None。
async fn load_decrypted_push_config(state: &AppState) -> AppResult<Option<JsonValue>> {
    let view = match settings::get_effective_raw(&state.public_db, "message-push", None).await {
        Ok(view) => view,
        // 分类未落库属于正常状态：没有任何推送渠道被配置过。
        Err(AppError::NotFound(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    if view.effective_config.is_null() {
        return Ok(None);
    }
    let decrypted = crypto::decrypt_config(
        view.effective_config,
        &state.config.credential_encryption_key,
    )?;
    Ok(Some(decrypted))
}

/// 公告发布页可选的小程序订阅模板选项（仅返回展示所需字段，不回传密钥/字段映射）。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MiniappTemplateOption {
    pub code: String,
    pub name: String,
    pub template_id: String,
    pub enabled: bool,
    pub is_default: bool,
}

/// 读取 message-push 配置中的小程序订阅模板列表，供公告发布页下拉选择。
/// 兼容旧单模板配置：templates 为空但顶层有 template_id 时，返回一个 code=default 的选项。
pub async fn list_miniapp_templates(state: &AppState) -> AppResult<Vec<MiniappTemplateOption>> {
    let Some(config) = load_decrypted_push_config(state).await? else {
        return Ok(Vec::new());
    };
    let Some(miniapp) = config.get("miniapp") else {
        return Ok(Vec::new());
    };
    let mut options = Vec::new();
    if let Some(items) = miniapp.get("templates").and_then(JsonValue::as_array) {
        for item in items {
            let code = item
                .get("code")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let template_id = item
                .get("template_id")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if code.is_empty() || template_id.is_empty() {
                continue;
            }
            let name = item
                .get("name")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| code.clone());
            options.push(MiniappTemplateOption {
                code,
                name,
                template_id,
                enabled: item.get("enabled").and_then(JsonValue::as_bool).unwrap_or(true),
                is_default: item
                    .get("is_default")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false),
            });
        }
    }
    if options.is_empty() {
        if let Some(id) = miniapp
            .get("template_id")
            .and_then(JsonValue::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            options.push(MiniappTemplateOption {
                code: "default".to_string(),
                name: "默认模板".to_string(),
                template_id: id.to_string(),
                enabled: true,
                is_default: true,
            });
        }
    }
    Ok(options)
}

/// 发布前按选定的小程序模板编码裁剪通道配置：把模板条目的 template_id/page/
/// miniprogram_state/field_map 提升到通道配置顶层，并注入 template_code，
/// 使 worker 解密快照后现有 `send_miniapp` 直接可用。
/// - `code` 为空：原样返回克隆（不裁剪）；
/// - `code` 非空但 templates 中无匹配：返回 `None`，由调用方报错。
pub fn apply_miniapp_template_code(channel_config: &JsonValue, code: &str) -> Option<JsonValue> {
    let code = code.trim();
    if code.is_empty() {
        return Some(channel_config.clone());
    }
    let templates = channel_config.get("templates").and_then(JsonValue::as_array)?;
    let item = templates.iter().find(|item| {
        item.get("code").and_then(JsonValue::as_str).map(str::trim) == Some(code)
    })?;
    let mut effective = channel_config.clone();
    let object = effective.as_object_mut()?;
    if let Some(id) = item
        .get("template_id")
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        object.insert("template_id".to_string(), json!(id));
    }
    if let Some(page) = item
        .get("page")
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        object.insert("page".to_string(), json!(page));
    }
    if let Some(state) = item
        .get("miniprogram_state")
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        object.insert("miniprogram_state".to_string(), json!(state));
    }
    if let Some(field_map) = item.get("field_map") {
        object.insert("field_map".to_string(), field_map.clone());
    }
    object.insert("template_code".to_string(), json!(code));
    Some(effective)
}

// ============================================================================
// WS 票据
// ============================================================================

pub fn issue_ws_ticket(user_id: i64) -> MessageTicketView {
    let ticket = realtime::issue_ticket(user_id, None);
    MessageTicketView {
        ticket,
        expires_in_seconds: realtime::TICKET_TTL_SECONDS,
    }
}

// ============================================================================
// 工具
// ============================================================================

fn parse_datetime(input: &str) -> AppResult<NaiveDateTime> {
    let value = input.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Ok(dt.naive_utc());
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        return Ok(dt);
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(date.and_hms_opt(0, 0, 0).unwrap_or_default());
    }
    Err(AppError::Validation(format!("时间格式无效：{input}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_miniapp_template_code_promotes_selected_template() {
        let cfg = json!({
            "enabled": true,
            "app_id": "wx",
            "app_secret": "s",
            "template_id": "legacy-top",
            "templates": [
                {"code": "other", "template_id": "t-other", "enabled": true},
                {"code": "weigh", "template_id": "t-weigh", "page": "pages/w",
                 "miniprogram_state": "trial",
                 "field_map": {"title": "thing1"}, "enabled": true}
            ]
        });
        let effective = apply_miniapp_template_code(&cfg, "weigh").expect("应命中模板");
        assert_eq!(effective["template_id"], json!("t-weigh"));
        assert_eq!(effective["page"], json!("pages/w"));
        assert_eq!(effective["miniprogram_state"], json!("trial"));
        assert_eq!(effective["field_map"]["title"], json!("thing1"));
        assert_eq!(effective["template_code"], json!("weigh"));
        assert!(effective["templates"].is_array());
    }

    #[test]
    fn apply_miniapp_template_code_unknown_returns_none_and_empty_code_clones() {
        let cfg = json!({"templates": [{"code": "a", "template_id": "t-a"}]});
        assert!(apply_miniapp_template_code(&cfg, "missing").is_none());
        let cloned = apply_miniapp_template_code(&cfg, "  ").expect("空 code 原样返回");
        assert_eq!(cloned, cfg);
    }

    #[test]
    fn dedupe_keeps_first_and_removes_duplicates() {
        let users = vec![
            RecipientSnapshot {
                user_id: 1,
                user_name: "a".into(),
                ..Default::default()
            },
            RecipientSnapshot {
                user_id: 2,
                user_name: "b".into(),
                ..Default::default()
            },
            RecipientSnapshot {
                user_id: 1,
                user_name: "a-dup".into(),
                ..Default::default()
            },
        ];
        let deduped = dedupe_snapshots(users);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].user_id, 1);
        assert_eq!(deduped[0].user_name, "a");
    }

    #[test]
    fn parse_datetime_supports_rfc3339_and_naive() {
        assert!(parse_datetime("2026-11-30T08:00:00Z").is_ok());
        assert!(parse_datetime("2026-11-30 08:00:00").is_ok());
        assert!(parse_datetime("2026-11-30").is_ok());
        assert!(parse_datetime("not-a-date").is_err());
    }

    #[test]
    fn selector_kind_validation_accepts_four_kinds() {
        for kind in ["all", "role", "org", "users"] {
            let selector = RecipientSelector {
                kind: kind.into(),
                ids: vec![1],
                include_children: false,
                targets: vec![],
            };
            assert_eq!(selector.kind(), kind);
        }
    }

    #[test]
    fn dedupe_keeps_same_id_across_recipient_types() {
        let users = vec![
            RecipientSnapshot {
                user_id: 1,
                recipient_type: "platform".into(),
                ..Default::default()
            },
            RecipientSnapshot {
                user_id: 1,
                recipient_type: "custom".into(),
                ..Default::default()
            },
            RecipientSnapshot {
                user_id: 1,
                recipient_type: "custom2".into(),
                ..Default::default()
            },
        ];
        assert_eq!(dedupe_snapshots(users).len(), 3);
    }
}
