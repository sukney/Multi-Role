//! 消息中心实时通道：进程内 WebSocket 票据存储 + 用户广播总线。
//!
//! 单实例部署：票据不建表，使用 `OnceLock + Mutex`，TTL 60s、一次性使用、绑定用户；
//! 广播总线按 `user_id` 维护连接集合，服务端发布帧后推送给该用户的全部在线连接。

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use uuid::Uuid;

/// WS 票据有效期（秒）。
pub const TICKET_TTL_SECONDS: u64 = 60;
/// 服务端心跳间隔（秒）。
pub const HEARTBEAT_INTERVAL_SECS: u64 = 30;
/// WebSocket 子协议名（契约冻结）。
pub const WS_SUBPROTOCOL: &str = "platform-message";

#[derive(Clone)]
struct TicketRecord {
    user_id: i64,
    token_expires_at: Option<i64>,
    expires_at: Instant,
}

static TICKETS: OnceLock<Mutex<HashMap<String, TicketRecord>>> = OnceLock::new();

fn tickets() -> &'static Mutex<HashMap<String, TicketRecord>> {
    TICKETS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 签发一次性 WS 票据，绑定用户与 JWT 过期时间（可选）。
pub fn issue_ticket(user_id: i64, token_expires_at: Option<i64>) -> String {
    issue_ticket_with_ttl(user_id, token_expires_at, TICKET_TTL_SECONDS)
}

fn issue_ticket_with_ttl(user_id: i64, token_expires_at: Option<i64>, ttl_secs: u64) -> String {
    let ticket = Uuid::new_v4().simple().to_string();
    let now = Instant::now();
    let mut store = tickets().lock().expect("ticket lock poisoned");
    // 顺手清理过期票据，避免无限增长。
    store.retain(|_, record| record.expires_at > now);
    store.insert(
        ticket.clone(),
        TicketRecord {
            user_id,
            token_expires_at,
            expires_at: now + Duration::from_secs(ttl_secs),
        },
    );
    ticket
}

/// 消费票据：一次性使用，过期 / 不存在返回 None。
pub fn consume_ticket(ticket: &str) -> Option<(i64, Option<i64>)> {
    let mut store = tickets().lock().expect("ticket lock poisoned");
    let record = store.remove(ticket)?;
    if record.expires_at <= Instant::now() {
        return None;
    }
    Some((record.user_id, record.token_expires_at))
}

// ============================================================================
// 广播总线
// ============================================================================

struct Session {
    id: u64,
    tx: mpsc::UnboundedSender<String>,
}

/// 按用户分组的进程内广播总线。
pub struct MessageHub {
    sessions: Mutex<HashMap<i64, Vec<Session>>>,
    next_id: Mutex<u64>,
}

impl MessageHub {
    fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            next_id: Mutex::new(1),
        }
    }

    /// 订阅某用户的帧流，返回 (会话 id, 接收端)。
    pub fn subscribe(&self, user_id: i64) -> (u64, mpsc::UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let id = {
            let mut next = self.next_id.lock().expect("hub id lock poisoned");
            let id = *next;
            *next += 1;
            id
        };
        self.sessions
            .lock()
            .expect("hub lock poisoned")
            .entry(user_id)
            .or_default()
            .push(Session { id, tx });
        (id, rx)
    }

    /// 取消订阅。
    pub fn unsubscribe(&self, user_id: i64, session_id: u64) {
        let mut sessions = self.sessions.lock().expect("hub lock poisoned");
        if let Some(list) = sessions.get_mut(&user_id) {
            list.retain(|session| session.id != session_id);
            if list.is_empty() {
                sessions.remove(&user_id);
            }
        }
    }

    /// 向某用户的全部在线连接广播一帧（best-effort，关闭的连接自动剔除）。
    pub fn publish(&self, user_id: i64, frame: &Value) {
        let payload = serde_json::to_string(frame).unwrap_or_default();
        let mut sessions = self.sessions.lock().expect("hub lock poisoned");
        if let Some(list) = sessions.get_mut(&user_id) {
            list.retain(|session| session.tx.send(payload.clone()).is_ok());
            if list.is_empty() {
                sessions.remove(&user_id);
            }
        }
    }

    /// 当前某用户的在线连接数（测试 / 观测用）。
    #[allow(dead_code)]
    pub fn online_count(&self, user_id: i64) -> usize {
        self.sessions
            .lock()
            .expect("hub lock poisoned")
            .get(&user_id)
            .map(|list| list.len())
            .unwrap_or(0)
    }
}

static HUB: OnceLock<Arc<MessageHub>> = OnceLock::new();

/// 全局广播总线单例。
pub fn hub() -> &'static Arc<MessageHub> {
    HUB.get_or_init(|| Arc::new(MessageHub::new()))
}

/// 连接守卫：Drop 时自动从总线注销，避免泄漏。
pub struct ConnectionGuard {
    user_id: i64,
    session_id: u64,
    hub: Arc<MessageHub>,
}

impl ConnectionGuard {
    pub fn new(user_id: i64, session_id: u64, hub: Arc<MessageHub>) -> Self {
        Self {
            user_id,
            session_id,
            hub,
        }
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.hub.unsubscribe(self.user_id, self.session_id);
    }
}

// ============================================================================
// 帧构造
// ============================================================================

/// 构造带 `type` 与 `eventId` 的服务端帧。
pub fn frame(frame_type: &str, extra: Value) -> Value {
    let mut object = serde_json::Map::new();
    object.insert("type".to_string(), Value::String(frame_type.to_string()));
    object.insert(
        "eventId".to_string(),
        Value::String(Uuid::new_v4().simple().to_string()),
    );
    if let Some(extra) = extra.as_object() {
        for (key, value) in extra {
            object.insert(key.clone(), value.clone());
        }
    }
    Value::Object(object)
}

pub fn connected_frame() -> Value {
    frame("connected", json!({}))
}

pub fn heartbeat_frame() -> Value {
    frame("heartbeat", json!({}))
}

/// 服务端判定客户端状态可能过期时下发的重同步帧（契约冻结帧名 `resync.requested`）。
///
/// 当前广播总线保留该帧构造能力，待接入具体触发点（如多端乱序、心跳失配）后调用。
#[allow(dead_code)]
pub fn resync_frame() -> Value {
    frame("resync.requested", json!({}))
}

pub fn message_created_frame(
    message_id: i64,
    title: &str,
    level: &str,
    category: &str,
    created_at: chrono::NaiveDateTime,
    unread_count: i64,
) -> Value {
    frame(
        "message.created",
        json!({
            "messageId": message_id.to_string(),
            "title": title,
            "level": level,
            "category": category,
            "createdAt": created_at,
            "unreadCount": unread_count,
        }),
    )
}

pub fn message_read_frame(message_id: i64, unread_count: i64) -> Value {
    frame(
        "message.read",
        json!({
            "messageId": message_id.to_string(),
            "unreadCount": unread_count,
        }),
    )
}

pub fn message_read_all_frame(unread_count: i64) -> Value {
    frame("message.read_all", json!({ "unreadCount": unread_count }))
}

pub fn message_revoked_frame(message_id: i64) -> Value {
    frame(
        "message.revoked",
        json!({ "messageId": message_id.to_string() }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_is_one_time_and_binds_user() {
        let ticket = issue_ticket(42, Some(1_700_000_000));
        let first = consume_ticket(&ticket).expect("首次消费应成功");
        assert_eq!(first.0, 42);
        assert_eq!(first.1, Some(1_700_000_000));
        assert!(consume_ticket(&ticket).is_none(), "票据必须一次性");
    }

    #[test]
    fn expired_ticket_is_rejected() {
        let ticket = issue_ticket_with_ttl(7, None, 0);
        std::thread::sleep(Duration::from_millis(10));
        assert!(consume_ticket(&ticket).is_none());
    }

    #[test]
    fn unknown_ticket_is_rejected() {
        assert!(consume_ticket("not-a-real-ticket").is_none());
    }

    #[tokio::test]
    async fn hub_delivers_to_subscriber_and_unsubscribes() {
        let hub = MessageHub::new();
        let (id, mut rx) = hub.subscribe(100);
        assert_eq!(hub.online_count(100), 1);
        hub.publish(100, &connected_frame());
        let received = rx.recv().await.expect("应收到广播");
        assert!(received.contains("connected"));
        hub.unsubscribe(100, id);
        assert_eq!(hub.online_count(100), 0);
    }

    #[test]
    fn frame_carries_type_and_event_id() {
        let value = message_read_frame(123, 5);
        assert_eq!(value["type"], "message.read");
        assert_eq!(value["messageId"], "123");
        assert_eq!(value["unreadCount"], 5);
        assert!(value["eventId"].as_str().is_some_and(|s| !s.is_empty()));
    }
}
