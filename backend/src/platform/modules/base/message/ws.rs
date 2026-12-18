//! 消息中心 WebSocket 升级与帧循环。
//!
//! 握手约定（契约第五节）：
//! - 子协议 `Sec-WebSocket-Protocol` 必须恰好两项：`platform-message` 与一次性票据；
//! - 票据经进程内 [`realtime::consume_ticket`] 校验（TTL 60s、一次性），失败返回 401；
//! - 升级成功后回写子协议并发送 `connected`，随后转发广播帧、响应应用层 `ping`、周期心跳。

use crate::shared::errors::{AppError, AppResult};
use crate::shared::message::realtime::{
    self, ConnectionGuard, HEARTBEAT_INTERVAL_SECS, WS_SUBPROTOCOL,
};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;

#[axboot_api_macro::api_route(get, path = "/platform/messages/ws", access = "public", skip_operation_log = true, summary = "消息中心 WebSocket 通道",
    responses((status = 101, description = "WebSocket 协议升级（子协议 platform-message）"),
        (status = 401, description = "票据无效或子协议不匹配")),
    tag = "platform-message")]
pub async fn messages_ws(headers: HeaderMap, ws: WebSocketUpgrade) -> AppResult<Response> {
    let ticket = extract_ticket(&headers)?;
    let (user_id, _token_expires_at) =
        realtime::consume_ticket(&ticket).ok_or(AppError::Unauthorized)?;

    let response = ws
        .protocols([WS_SUBPROTOCOL])
        .on_upgrade(move |socket| handle_socket(socket, user_id));
    Ok(response)
}

/// 从 `Sec-WebSocket-Protocol` 头解析 `platform-message, <ticket>`。
fn extract_ticket(headers: &HeaderMap) -> AppResult<String> {
    let value = headers
        .get("sec-websocket-protocol")
        .and_then(|value| value.to_str().ok())
        .ok_or(AppError::Unauthorized)?;
    let items: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if items.len() != 2 || items[0] != WS_SUBPROTOCOL || items[1].is_empty() {
        return Err(AppError::Unauthorized);
    }
    Ok(items[1].to_string())
}

async fn handle_socket(socket: WebSocket, user_id: i64) {
    let (mut sender, mut receiver) = socket.split();
    let (session_id, mut hub_rx) = realtime::hub().subscribe(user_id);
    let _guard = ConnectionGuard::new(user_id, session_id, realtime::hub().clone());

    let connected = realtime::connected_frame().to_string();
    if sender.send(Message::Text(connected.into())).await.is_err() {
        return;
    }

    let mut heartbeat = tokio::time::interval(Duration::from_secs(HEARTBEAT_INTERVAL_SECS));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            maybe_message = receiver.next() => {
                match maybe_message {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                            if value.get("type").and_then(|item| item.as_str()) == Some("ping") {
                                let _ = sender.send(Message::Text(r#"{"type":"pong"}"#.into())).await;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = sender.send(Message::Pong(payload)).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
            Some(frame) = hub_rx.recv() => {
                if sender.send(Message::Text(frame.into())).await.is_err() {
                    break;
                }
            }
            _ = heartbeat.tick() => {
                let frame = realtime::heartbeat_frame().to_string();
                if sender.send(Message::Text(frame.into())).await.is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn ticket_header_requires_exact_two_items() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "sec-websocket-protocol",
            HeaderValue::from_static("platform-message, abc123"),
        );
        assert_eq!(extract_ticket(&headers).unwrap(), "abc123");

        let mut bad = HeaderMap::new();
        bad.insert(
            "sec-websocket-protocol",
            HeaderValue::from_static("other, abc"),
        );
        assert!(extract_ticket(&bad).is_err());

        let mut missing = HeaderMap::new();
        missing.insert(
            "sec-websocket-protocol",
            HeaderValue::from_static("platform-message"),
        );
        assert!(extract_ticket(&missing).is_err());

        assert!(extract_ticket(&HeaderMap::new()).is_err());
    }
}
