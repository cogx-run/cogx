//! 页面连接服务：连接句柄、宿主连接登记、事件订阅总线与页面可见性状态。
//!
//! WS 与 IPC 传输层共用同一套连接编号与字节帧通道；业务层只调用这里的方法，
//! 不直接操作底层映射与锁。

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use crate::address::CONTROL_WINDOW_LABEL;
use crate::bus::EventBus;
use crate::contract::EventName;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::liveness::PageStateTracker;
use serde_json::Value;
use tokio::sync::mpsc::Receiver;
use tokio::sync::mpsc::Sender;

/// 单条页面连接的发送队列容量；队列满时丢弃新帧，避免慢客户端拖垮内存。
pub const CONNECTION_CHANNEL_CAPACITY: usize = 256;

/// 一条页面连接的发送句柄：WS 或 IPC 任务从通道读出已编码的二进制帧并发送。
#[derive(Debug, Clone)]
pub struct ConnectionHandle {
    /// 有界发送端；业务层只投递字节帧，不关心底层 socket 状态。
    pub sender: Sender<Vec<u8>>,
}

/// 一条宿主页面连接的登记：所属窗口标签与工作区归属。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConnection {
    /// 页面连接编号。
    pub connection_id: PageConnectionId,
    /// 所属窗口标签；无窗口环境测试令牌可为空。
    pub window_label: Option<String>,
    /// 所属工作区；控制中心与弹窗为空，工作区类窗口用于按工作区过滤广播。
    pub workspace_id: Option<WorkspaceId>,
}

impl HostConnection {
    /// 是否接收该事件数据的广播：带 workspace_id 的事件只投递给对应工作区窗口。
    pub fn accepts_event(&self, data: &Value) -> bool {
        let Some(target) = data.get("workspace_id").and_then(Value::as_str) else {
            return true;
        };
        match &self.workspace_id {
            Some(own) => own.as_str() == target,
            None => true,
        }
    }
}

/// 页面连接服务：统一持有连接句柄表、宿主连接表、事件订阅总线与页面可见性状态。
pub struct ConnectionService {
    /// 页面连接编号到发送句柄的映射。
    connections: Mutex<HashMap<PageConnectionId, ConnectionHandle>>,
    /// 当前已登记的宿主页面连接，用于按作用域广播宿主状态变化。
    host_connections: Mutex<HashMap<PageConnectionId, HostConnection>>,
    /// 事件订阅总线；连接断开或实例结束时按连接清理。
    bus: Mutex<EventBus>,
    /// 顶层插件页面连接的状态同步记录；只做纯状态计算。
    page_states: Mutex<PageStateTracker>,
    /// 已登记为顶层插件页面的连接集合，供注入推送过滤同源子页面。
    top_connections: Mutex<HashSet<PageConnectionId>>,
    /// 页面连接编号自增计数器。
    next_connection_id: AtomicU64,
}

impl Default for ConnectionService {
    fn default() -> Self {
        Self {
            connections: Mutex::new(HashMap::new()),
            host_connections: Mutex::new(HashMap::new()),
            bus: Mutex::new(EventBus::new()),
            page_states: Mutex::new(PageStateTracker::new()),
            top_connections: Mutex::new(HashSet::new()),
            next_connection_id: AtomicU64::new(0),
        }
    }
}

impl ConnectionService {
    /// 生成下一个页面连接编号，从 1 开始单调递增。
    pub fn next_connection_id(&self) -> PageConnectionId {
        let value = self.next_connection_id.fetch_add(1, Ordering::SeqCst);
        PageConnectionId(value + 1)
    }

    /// 登记一条页面连接并返回发送通道；调用方持有接收端消费发送帧。
    pub fn register(&self) -> (PageConnectionId, Sender<Vec<u8>>, Receiver<Vec<u8>>) {
        let connection_id = self.next_connection_id();
        let (tx, rx) = tokio::sync::mpsc::channel::<Vec<u8>>(CONNECTION_CHANNEL_CAPACITY);
        {
            let mut connections = self
                .connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            connections.insert(connection_id, ConnectionHandle { sender: tx.clone() });
        }
        (connection_id, tx, rx)
    }

    /// 向指定页面连接投递一条已编码的二进制帧；队列满或连接已关闭时返回 false。
    pub fn send_frame(&self, connection: PageConnectionId, bytes: Vec<u8>) -> bool {
        let sender = {
            let connections = self
                .connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match connections.get(&connection) {
                Some(handle) => handle.sender.clone(),
                None => return false,
            }
        };
        sender.try_send(bytes).is_ok()
    }

    /// 移除页面连接句柄、其全部订阅与页面可见性记录（不触碰宿主连接登记）。
    pub fn remove_runtime(&self, connection_id: PageConnectionId) {
        {
            let mut connections = self
                .connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            connections.remove(&connection_id);
        }
        {
            let mut bus = self
                .bus
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            bus.remove_connection(connection_id);
        }
        {
            let mut page_states = self
                .page_states
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            page_states.remove(connection_id);
        }
        {
            let mut top = self
                .top_connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            top.remove(&connection_id);
        }
    }

    /// 登记一条宿主页面连接的窗口标签与作用域。
    pub fn register_host(&self, connection_id: PageConnectionId, entry: HostConnection) {
        let mut connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.insert(connection_id, entry);
    }

    /// 移除一条宿主页面连接登记。
    pub fn remove_host(&self, connection_id: PageConnectionId) {
        let mut connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.remove(&connection_id);
    }

    /// 复制当前全部宿主连接登记，供按作用域过滤广播。
    pub fn host_connections_snapshot(&self) -> Vec<HostConnection> {
        let connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.values().cloned().collect()
    }

    /// 列出指定窗口标签名下的全部宿主连接编号。
    pub fn host_connections_for_window(&self, window_label: &str) -> Vec<PageConnectionId> {
        let connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut ids: Vec<PageConnectionId> = Vec::new();
        for item in connections.values() {
            if item.window_label.as_deref() == Some(window_label) {
                ids.push(item.connection_id);
            }
        }
        ids
    }

    /// 当前是否有控制中心页面连接在线。
    pub fn has_control(&self) -> bool {
        let connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections
            .values()
            .any(|item| item.window_label.as_deref() == Some(CONTROL_WINDOW_LABEL))
    }

    /// 登记一条事件订阅。
    pub fn subscribe(
        &self,
        connection_id: PageConnectionId,
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        id: u64,
        callback_id: u64,
        events: Vec<EventName>,
    ) -> anyhow::Result<()> {
        let mut bus = self
            .bus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        bus.subscribe(
            connection_id,
            workspace_id,
            plugin_id,
            id,
            callback_id,
            events,
        )
    }

    /// 解绑当前连接上的指定订阅。
    pub fn unsubscribe(&self, connection_id: PageConnectionId, id: u64) {
        let mut bus = self
            .bus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        bus.unsubscribe(connection_id, id);
    }

    /// 查找订阅了指定事件的目标连接（去重并排序）。
    pub fn subscribed_connections(
        &self,
        event: &EventName,
        workspace_id: &WorkspaceId,
        recipients: &[PluginId],
    ) -> Vec<PageConnectionId> {
        let bus = self
            .bus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        bus.subscribed_connections(event, workspace_id, recipients)
    }

    /// 登记顶层插件页面的初始可见性基线。
    pub fn register_page_state(&self, connection_id: PageConnectionId, visible: bool, now_ms: i64) {
        let mut tracker = self
            .page_states
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tracker.register(connection_id, visible, now_ms);
        let mut top = self
            .top_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        top.insert(connection_id);
    }

    /// 判断一条插件页面连接是否登记为顶层页面。
    pub fn is_top_connection(&self, connection_id: PageConnectionId) -> bool {
        let top = self
            .top_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        top.contains(&connection_id)
    }

    /// 记录一次页面上报的可见性；翻转时返回新值。
    pub fn record_page_state(
        &self,
        connection_id: PageConnectionId,
        visible: bool,
        now_ms: i64,
    ) -> Option<bool> {
        let mut tracker = self
            .page_states
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tracker.record_state(connection_id, visible, now_ms)
    }

    /// 找出超时未同步状态且可见的连接；每条连接每个故障周期只返回一次。
    pub fn poll_page_state_timeouts(&self, now_ms: i64, timeout_ms: i64) -> Vec<PageConnectionId> {
        let mut tracker = self
            .page_states
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tracker.poll_timeouts(now_ms, timeout_ms)
    }

    /// 测试专用：直接插入一条连接句柄。
    #[cfg(test)]
    pub fn insert_connection_for_test(
        &self,
        connection_id: PageConnectionId,
        sender: Sender<Vec<u8>>,
    ) {
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.insert(connection_id, ConnectionHandle { sender });
    }

    /// 测试专用：当前连接句柄数量。
    #[cfg(test)]
    pub fn connection_count(&self) -> usize {
        let connections = self
            .connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.len()
    }

    /// 测试专用：当前宿主连接数量。
    #[cfg(test)]
    pub fn host_connection_count(&self) -> usize {
        let connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.len()
    }

    /// 测试专用：当前订阅总数。
    #[cfg(test)]
    pub fn subscription_count(&self) -> usize {
        let bus = self
            .bus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        bus.subscription_count()
    }
}
