//! 壁纸镜像的鼠标同步中继：源插件页通过 WS 上报指针事件，低延迟转发给对应壁纸镜像页。
//!
//! 同一工作区与插件的所有源连接与壁纸连接按通道配对；源连接全部断开时通知壁纸隐藏光圈。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::Message;
use axum::extract::ws::WebSocket;
use axum::extract::ws::WebSocketUpgrade;
use axum::response::Response;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use cogx_core::lock_recover;
use futures_util::SinkExt;
use futures_util::StreamExt;
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;

use crate::state::ServerState;

/// 握手消息最大长度（字节）。
const HANDSHAKE_MAX_BYTES: usize = 4096;
/// 握手等待超时时间（秒）。
const HANDSHAKE_TIMEOUT_SECS: u64 = 5;
/// 同步连接心跳间隔（秒）。
const PING_INTERVAL_SECS: u64 = 20;

/// 同步配对键：同一工作区与插件的正常实例和壁纸镜像配对。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SyncKey {
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
}

// 一条已注册连接的发送端与编号。
struct SenderSlot {
    id: u64,
    sender: UnboundedSender<String>,
}

/// 一条配对通道：源连接集合与壁纸连接集合。
#[derive(Default)]
struct PairChannel {
    sources: Vec<SenderSlot>,
    wallpapers: Vec<SenderSlot>,
}

/// 壁纸同步中继中心：放在 ServerState 中跨连接共享。
#[derive(Default)]
pub struct WallpaperSyncHub {
    inner: std::sync::Mutex<HashMap<SyncKey, PairChannel>>,
    next_id: AtomicU64,
}

impl WallpaperSyncHub {
    /// 创建空中继中心。
    pub fn new() -> Self {
        Self::default()
    }

    // 分配连接编号并登记连接；返回连接编号。
    fn register(&self, key: SyncKey, role: SyncRole, sender: UnboundedSender<String>) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let mut guard = lock_recover(&self.inner);
        let channel = guard.entry(key).or_default();
        let slot = SenderSlot { id, sender };
        match role {
            SyncRole::Source => channel.sources.push(slot),
            SyncRole::Wallpaper => channel.wallpapers.push(slot),
        }
        id
    }

    // 注销连接：源连接全部断开时通知壁纸隐藏光圈；配对为空时移除键。
    fn unregister(&self, key: &SyncKey, role: SyncRole, id: u64) {
        let mut guard = lock_recover(&self.inner);
        let Some(channel) = guard.get_mut(key) else {
            return;
        };
        let mut hide_needed = false;
        match role {
            SyncRole::Source => {
                channel.sources.retain(|slot| slot.id != id);
                if channel.sources.is_empty() {
                    hide_needed = true;
                }
            }
            SyncRole::Wallpaper => {
                channel.wallpapers.retain(|slot| slot.id != id);
            }
        }
        if hide_needed {
            for slot in &channel.wallpapers {
                let _ = slot.sender.send("hide".to_string());
            }
        }
        if channel.sources.is_empty() && channel.wallpapers.is_empty() {
            guard.remove(key);
        }
    }

    // 把源连接发来的一条指针消息转发给全部壁纸连接。
    fn relay_from_source(&self, key: &SyncKey, message: String) {
        let guard = lock_recover(&self.inner);
        let Some(channel) = guard.get(key) else {
            return;
        };
        for slot in &channel.wallpapers {
            let _ = slot.sender.send(message.clone());
        }
    }
}

/// 连接角色：正常交互插件页作为源，壁纸镜像页作为接收端。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SyncRole {
    Source,
    Wallpaper,
}

/// 握手消息：首条文本消息携带令牌与角色。
#[derive(Debug, Deserialize)]
struct SyncHandshake {
    token: String,
    role: SyncRole,
}

/// `/__plugin_api/wallpaper-sync` 入口：升级 WebSocket 并在握手校验后接入中继。
pub async fn handler(State(state): State<Arc<ServerState>>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(1024 * 1024)
        .max_frame_size(1024 * 1024)
        .on_upgrade(move |socket| handle_socket(state, socket))
}

// 单条同步连接：先握手鉴权，再按角色收发文本消息。
async fn handle_socket(state: Arc<ServerState>, socket: WebSocket) {
    let (mut sender, mut receiver) = socket.split();
    let handshake =
        match tokio::time::timeout(Duration::from_secs(HANDSHAKE_TIMEOUT_SECS), receiver.next())
            .await
        {
            Ok(Some(Ok(Message::Text(text)))) => text.to_string(),
            _ => return,
        };
    if handshake.len() > HANDSHAKE_MAX_BYTES {
        return;
    }
    let parsed: SyncHandshake = match serde_json::from_str(&handshake) {
        Ok(value) => value,
        Err(_) => return,
    };
    let token_text = parsed.token;
    let identity = match state
        .core
        .call(move |core| core.authenticate(&token_text))
        .await
    {
        Ok(Some(value)) => value,
        _ => return,
    };
    let Some(key) = resolve_sync_key(&identity, parsed.role) else {
        let _ = sender.send(Message::Close(None)).await;
        return;
    };
    let (tx, mut rx) = unbounded_channel::<String>();
    let connection_id = state.wallpaper_sync.register(key.clone(), parsed.role, tx);
    let mut ping_interval = tokio::time::interval(Duration::from_secs(PING_INTERVAL_SECS));
    loop {
        tokio::select! {
            outgoing = rx.recv() => {
                let Some(message) = outgoing else {
                    break;
                };
                if sender.send(Message::Text(message.into())).await.is_err() {
                    break;
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if parsed.role == SyncRole::Source {
                            state.wallpaper_sync.relay_from_source(&key, text.to_string());
                        }
                    }
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                    Some(Ok(Message::Close(_))) => break,
                    Some(Err(_)) => break,
                    None => break,
                    _ => {}
                }
            }
            _ = ping_interval.tick() => {
                if sender.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    state
        .wallpaper_sync
        .unregister(&key, parsed.role, connection_id);
}

// 根据令牌身份与声明角色解析配对键：壁纸必须是镜像令牌，源必须是正常插件令牌。
fn resolve_sync_key(identity: &TokenIdentity, role: SyncRole) -> Option<SyncKey> {
    let is_wallpaper = identity.is_wallpaper();
    let valid = match role {
        SyncRole::Wallpaper => is_wallpaper,
        SyncRole::Source => identity.is_plugin() && !is_wallpaper,
    };
    if !valid {
        return None;
    }
    Some(SyncKey {
        workspace_id: identity.workspace_id()?.clone(),
        plugin_id: identity.plugin_id()?,
    })
}
