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
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::MissedTickBehavior;

use super::auth::HostRoute;
use super::dispatch;
use crate::state::ConnectionHandle;
use crate::state::ServerState;

/// 协议层 ping 间隔；一个周期没回 pong 就关闭连接。
const PING_INTERVAL_SECS: u64 = 15;

/// `/__cogxapi/ws` 入口：仅宿主域允许升级为 WebSocket。
///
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
    let connection_id = state.next_connection_id();
    let (tx, mut rx) = unbounded_channel::<Vec<u8>>();
    {
        let mut connections = match state.connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(connection_id, ConnectionHandle { sender: tx.clone() });
    }
    let (mut sender, mut receiver) = socket.split();
    let mut ping_interval = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(PING_INTERVAL_SECS),
        Duration::from_secs(PING_INTERVAL_SECS),
    );
    ping_interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut awaiting_pong = false;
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
                        // 单条连接上的请求并发处理，慢调用不堵后面的快调用。
                        tokio::spawn(async move {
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
                        state.logger.log_system(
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
                    break;
                }
                awaiting_pong = true;
                if sender.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    cleanup_connection(&state, connection_id);
}

// 连接断开时清理连接句柄、宿主连接登记、该连接的全部订阅、心跳状态以及实例上的页面连接记录。
fn cleanup_connection(state: &ServerState, connection_id: PageConnectionId) {
    state.remove_host_connection(connection_id);
    // 定时器绑定页面连接：连接断开会作废旧页面的回调，重连由注入脚本重放注册。
    if let Some(timers) = &state.timers {
        timers.clear_connection(connection_id);
    }
    {
        let mut connections = match state.connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.remove(&connection_id);
    }
    {
        let mut bus = match state.bus.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        bus.remove_connection(connection_id);
    }
    {
        let mut liveness = match state.liveness.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        liveness.remove(connection_id);
    }
    {
        let mut instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.detach_connection(connection_id);
    }
}
