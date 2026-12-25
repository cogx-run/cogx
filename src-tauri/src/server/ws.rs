use std::sync::Arc;
use std::time::Duration;

use axum::Extension;
use axum::body::Body;
use axum::extract::State;
use axum::extract::ws::Message;
use axum::extract::ws::WebSocket;
use axum::extract::ws::WebSocketUpgrade;
use axum::http::StatusCode;
use axum::response::Response;
use cogx_core::contract::FRAME_MESSAGE_MAX_BYTES;
use cogx_core::contract::PageConnectionId;
use futures_util::SinkExt;
use futures_util::StreamExt;
use tokio::sync::Semaphore;
use tokio::time::MissedTickBehavior;

use super::auth::HostRoute;
use super::dispatch;
use crate::state::ServerState;

/// 协议层 ping 间隔；一个周期没回 pong 就关闭连接。
const PING_INTERVAL_SECS: u64 = 15;

/// 单条连接允许同时处理的请求上限；超出的请求在读取循环里排队等待，形成背压。
const MAX_CONCURRENT_REQUESTS: usize = 64;

/// `/__plugin_api/ws` 入口：宿主域允许升级为 WebSocket，插件域拒绝。
///
/// 连接本身不做身份绑定，每条请求按令牌识别身份与作用域；
/// 本模块只负责传输层：升级、收发二进制帧、连接生命周期与关闭清理；帧格式与业务分派交给 dispatch。
pub async fn handler(
    State(state): State<Arc<ServerState>>,
    Extension(route): Extension<HostRoute>,
    ws: WebSocketUpgrade,
) -> Response {
    match route {
        HostRoute::Host => ws
            .max_message_size(FRAME_MESSAGE_MAX_BYTES)
            .max_frame_size(FRAME_MESSAGE_MAX_BYTES)
            .on_upgrade(move |socket| handle_socket(state, socket)),
        HostRoute::Plugin { .. } => {
            let mut response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::NOT_FOUND;
            response
        }
    }
}

// 单条页面连接的生命周期：注册连接、并发接收二进制帧、发送响应/推送与协议层心跳。
async fn handle_socket(state: Arc<ServerState>, socket: WebSocket) {
    let (connection_id, tx, mut rx) = match state.core.call(|core| core.register_connection()).await
    {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger().log_system(
                "error",
                None,
                None,
                "ws.connection",
                "INTERNAL",
                Some(message.as_str()),
            );
            return;
        }
    };
    state.logger().log_system(
        "info",
        None,
        None,
        "ws.connection",
        "OPENED",
        Some(format!("connection={}", connection_id.0).as_str()),
    );
    let (mut sender, mut receiver) = socket.split();
    let mut ping_interval = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(PING_INTERVAL_SECS),
        Duration::from_secs(PING_INTERVAL_SECS),
    );
    ping_interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut awaiting_pong = false;
    let request_permits = Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS));
    loop {
        tokio::select! {
            outgoing = rx.recv() => {
                match outgoing {
                    Some(bytes) => {
                        if sender.send(Message::Binary(bytes.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Binary(bytes))) => {
                        let raw = bytes.to_vec();
                        let task_state = state.clone();
                        let task_tx = tx.clone();
                        // 单条连接上的请求并发处理，慢调用不堵后面的快调用；并发数受信号量约束。
                        let permit = match request_permits.clone().acquire_owned().await {
                            Ok(value) => value,
                            Err(_) => break,
                        };
                        tokio::spawn(async move {
                            let _permit = permit;
                            dispatch::process_binary_message(
                                &task_state,
                                connection_id,
                                &task_tx,
                                raw,
                            )
                            .await;
                        });
                    }
                    Some(Ok(Message::Text(_))) => {
                        // 统一走二进制帧；文本帧直接忽略并记警告，不关闭连接。
                        state.logger().log_system(
                            "warn",
                            None,
                            None,
                            "ws.frame",
                            "INVALID_FRAME",
                            Some("text frame ignored"),
                        );
                    }
                    Some(Ok(Message::Ping(_))) => {
                        // axum 底层自动回 pong。
                    }
                    Some(Ok(Message::Pong(_))) => {
                        awaiting_pong = false;
                    }
                    Some(Ok(Message::Close(_))) => break,
                    Some(Err(_)) => break,
                    None => break,
                }
            }
            _ = ping_interval.tick() => {
                if awaiting_pong {
                    state.logger().log_system(
                        "warn",
                        None,
                        None,
                        "ws.connection",
                        "PONG_TIMEOUT",
                        Some(format!("connection={}", connection_id.0).as_str()),
                    );
                    break;
                }
                awaiting_pong = true;
                if sender.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    cleanup_connection(&state, connection_id).await;
}

// 连接断开时清理连接句柄、宿主连接登记、该连接的全部订阅、心跳状态、定时器与实例页面连接记录。
async fn cleanup_connection(state: &ServerState, connection_id: PageConnectionId) {
    if let Err(error) = state
        .core
        .call(move |core| core.cleanup_connection(connection_id))
        .await
    {
        let message = error.to_string();
        state.logger().log_system(
            "warn",
            None,
            None,
            "ws.connection",
            "CLEANUP_FAILED",
            Some(message.as_str()),
        );
    }
    state.logger().log_system(
        "info",
        None,
        None,
        "ws.connection",
        "CLOSED",
        Some(format!("connection={}", connection_id.0).as_str()),
    );
}
