//! 宿主共享状态：内存令牌表、页面连接、订阅、心跳、通知、限流与 fetch 并发闸门。
//!
//! 状态按职责拆分在 `host_events`（宿主连接与广播）、`tokens`（令牌与实例生命周期）、
//! `notify`（通知、确认与限流）、`fetch_limits`（出网并发闸门）和 `tests`（单元测试）子模块中维护。

mod batch;
mod fault;
mod fetch_limits;
mod host_events;
mod language;
mod memory;
mod notify;
mod plugin_config;
mod tokens;

pub(crate) use batch::BatchItem;
pub(crate) use batch::BatchQueue;
pub(crate) use batch::WakePlacement;

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use cogx_core::GlobalSettingsStore;
use cogx_core::HostScope;
use cogx_core::MountSourceRegistry;
use cogx_core::RateLimiter;
use cogx_core::TokenTable;
use cogx_core::WorkspaceRegistry;
use cogx_core::bus::EventBus;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::UiLabels;
use cogx_core::contract::WorkspaceDataView;
use cogx_core::contract::WorkspaceId;
use cogx_core::liveness::PageStateTracker;
use tokio::sync::mpsc::UnboundedSender;

pub(crate) use fetch_limits::FetchLimits;
pub use tokens::RegisteredInstance;

use crate::notify::NotificationRecord;
use crate::notify::PendingConfirm;
use crate::window::WindowRequest;
use crate::workspace::WorkspaceRuntime;
use cogx_core::logs::JsonlLogger;

/// 一条页面连接的发送句柄：WS 任务从通道读出已编码的二进制帧并发送。
#[derive(Debug, Clone)]
pub struct ConnectionHandle {
    /// 无界发送端；业务层只投递字节帧，不关心底层 socket 状态。
    pub sender: UnboundedSender<Vec<u8>>,
}

/// 一条宿主页面连接的登记：所属窗口标签与由令牌推导的作用域。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostConnection {
    /// 页面连接编号。
    pub(crate) connection_id: PageConnectionId,
    /// 所属窗口标签；无窗口环境测试令牌可为空。
    pub(crate) window_label: Option<String>,
    /// 宿主 API 作用域，用于校验方法并过滤广播。
    pub(crate) scope: HostScope,
}

/// 插件域对应的静态资源目录与 `index.html` 元数据。
#[derive(Debug, Clone)]
pub struct PluginAsset {
    /// 插件根目录，用于静态资源服务。
    pub directory: PathBuf,
    /// 扫描时解析好的元数据，直接写入引导数据。
    pub meta: PluginMeta,
}

/// 宿主共享状态：内存令牌表、页面连接表、订阅表、工作区运行时与日志。
pub struct ServerState {
    /// 本地服务实际监听端口，用于 Host 校验与引导数据地址拼接。
    pub(crate) port: u16,
    /// 内存令牌表：以令牌为键统一管理宿主窗口与插件实例的身份、生命周期与授权快照。
    pub(crate) tokens: Mutex<TokenTable>,
    /// 已通过 `plugin.exit` 结束的插件令牌：后续请求按 NOT_FOUND 拒绝，提示实例已结束。
    pub(crate) ended_tokens: Mutex<HashSet<String>>,
    /// 页面连接编号到发送句柄的映射。
    pub(crate) connections: Mutex<HashMap<PageConnectionId, ConnectionHandle>>,
    /// 事件订阅表；连接断开或实例结束时按连接清理。
    pub(crate) bus: Mutex<EventBus>,
    /// 顶层插件页面连接的状态同步记录；只做纯状态计算。
    pub(crate) page_states: Mutex<PageStateTracker>,
    /// 下发给插件页面的状态同步间隔（毫秒）；为 0 表示不要求周期同步。
    pub(crate) state_sync_interval_ms: u64,
    /// 故障事件出口；窗口层监听后弹窗让用户选择关闭/重启。
    pub(crate) fault_sender: Mutex<Option<UnboundedSender<PluginFault>>>,
    /// 插件域到目录与元数据的统一映射；只在实例运行期间存在。
    pub(crate) plugin_assets: RwLock<HashMap<String, PluginAsset>>,
    /// 全局工作区登记表的内存镜像。
    pub(crate) workspace_registry: Mutex<WorkspaceRegistry>,
    /// 已打开工作区的运行时；键为工作区短 ID。
    pub(crate) workspaces: RwLock<HashMap<WorkspaceId, Arc<WorkspaceRuntime>>>,
    /// 当前已登记的宿主页面连接，用于按作用域广播宿主状态变化。
    pub(crate) host_connections: Mutex<HashMap<PageConnectionId, HostConnection>>,
    /// 窗口操作请求出口；测试或无窗口环境下为空。
    pub(crate) window_requests: Mutex<Option<UnboundedSender<WindowRequest>>>,
    /// 新实例 ready 握手超时秒数；为 0 时不看护。
    pub(crate) ready_timeout_secs: u64,
    /// 宿主页静态资源根目录。
    pub(crate) host_root: PathBuf,
    /// 随客户端打包的只读内置插件源码根目录。
    pub(crate) built_in_root: PathBuf,
    /// 注入脚本内容，按请求直接返回给插件域。
    pub(crate) inject_script: String,
    /// Weblet 的 IPC 注入脚本内容，由引擎级初始化脚本内联。
    pub(crate) ipc_inject_script: String,
    /// 源码导入上传缓存根目录（`~/.cogx_global/cache/import`），不写工作区。
    pub(crate) import_root: PathBuf,
    /// 上传会话 `meta.json` 读改写锁，避免并发上传互相覆盖状态。
    pub(crate) upload_meta_lock: Mutex<()>,
    /// JSONL 日志写入器。
    pub(crate) logger: JsonlLogger,
    /// 页面连接编号自增计数器。
    pub(crate) next_connection_id: AtomicU64,
    /// 宿主唯一计时服务；单元测试直接构造状态时可为空。
    pub(crate) timers: Option<Arc<crate::timer::TimerService>>,
    /// 全局设置存储（`settings.json`）。
    pub(crate) settings: GlobalSettingsStore,
    /// 前端下发的原生界面文案：托盘菜单与 Rust 创建的窗口标题。
    pub(crate) ui_labels: Mutex<UiLabels>,
    /// 全局缓存根目录（`~/.cogx_global/cache`）。
    pub(crate) cache_root: PathBuf,
    /// 启动流程计算出的“是否打开控制中心”标记，供窗口层初始化使用。
    pub(crate) startup_show_control: AtomicBool,
    /// 数据管理磁盘统计缓存；按工作区保存最近一次异步统计结果。
    pub(crate) data_cache: RwLock<HashMap<WorkspaceId, WorkspaceDataView>>,
    /// 插件 API 限流状态（notify / confirm 等）。
    pub(crate) rate_limiter: Mutex<RateLimiter>,
    /// 出网 fetch 并发闸门：单实例并发 8、排队 32，全局并发 64。
    pub(crate) fetch_limits: Mutex<FetchLimits>,
    /// 尚未点击或自动消失的通知记录；键为通知编号。
    pub(crate) notifications: Mutex<HashMap<String, NotificationRecord>>,
    /// 等待用户应答的确认请求；键为请求编号。
    pub(crate) pending_confirms: Mutex<HashMap<String, PendingConfirm>>,
    /// 通知与确认窗口编号自增计数器。
    pub(crate) next_notification_id: AtomicU64,
    /// 等待用户处理的插件故障记录；键为故障编号。
    pub(crate) pending_faults: Mutex<HashMap<String, PluginFault>>,
    /// 插件启动前的进程树内存基线（字节）；键为插件域。
    pub(crate) memory_baselines: Mutex<HashMap<String, u64>>,
    /// 插件级内存估算结果（字节）；键为插件域。
    pub(crate) plugin_memory: Mutex<HashMap<String, u64>>,
    /// 全局挂载源登记表。
    pub(crate) mount_sources: Arc<MountSourceRegistry>,
    /// 工作区级批量启动队列。
    pub(crate) batch_queues: Mutex<HashMap<WorkspaceId, BatchQueue>>,
    /// 控制中心尚未连接时暂存的一次插件面板定位请求。
    pub(crate) pending_settings_open: Mutex<Option<serde_json::Value>>,
    /// Tauri 应用句柄；测试或无窗口环境为空。
    pub(crate) app_handle: Option<tauri::AppHandle>,
}

impl ServerState {
    /// 刷出日志写线程队列；日志查询、测试读取日志文件前使用。
    pub fn flush_logs(&self) {
        self.logger.flush();
    }

    /// 生成下一个页面连接编号，从 1 开始单调递增。
    pub fn next_connection_id(&self) -> PageConnectionId {
        let value = self.next_connection_id.fetch_add(1, Ordering::SeqCst);
        PageConnectionId(value + 1)
    }

    /// 登记一条页面连接并返回发送通道；WS 与 IPC 传输层共用同一套连接编号与字节帧通道。
    pub fn register_connection(
        &self,
    ) -> (
        PageConnectionId,
        UnboundedSender<Vec<u8>>,
        tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    ) {
        let connection_id = self.next_connection_id();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
        {
            let mut connections = match self.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            connections.insert(connection_id, ConnectionHandle { sender: tx.clone() });
        }
        (connection_id, tx, rx)
    }

    /// 记录启动流程计算出的控制中心显示标记。
    pub fn set_startup_show_control(&self, value: bool) {
        self.startup_show_control.store(value, Ordering::SeqCst);
    }

    /// 启动时是否应显示控制中心窗口。
    pub fn should_open_startup_control(&self) -> bool {
        self.startup_show_control.load(Ordering::SeqCst)
    }

    /// 当前配置是否接入了窗口层（测试或无窗口环境为 false）。
    pub(crate) fn has_window_layer(&self) -> bool {
        let guard = match self.window_requests.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.is_some()
    }

    /// 清理一条连接上的全部运行时记录：宿主登记、连接句柄、订阅、心跳、定时器与实例连接。
    pub(crate) fn cleanup_connection(&self, connection_id: PageConnectionId) {
        self.remove_host_connection(connection_id);
        if let Some(timers) = &self.timers {
            timers.clear_connection(connection_id);
        }
        {
            let mut connections = match self.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            connections.remove(&connection_id);
        }
        {
            let mut bus = match self.bus.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            bus.remove_connection(connection_id);
        }
        {
            let mut page_states = match self.page_states.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            page_states.remove(connection_id);
        }
        {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.detach_connection(connection_id);
        }
    }

    /// 记录插件故障并通知窗口层：只提示用户，不自动关闭或重启插件。
    pub fn report_fault(
        &self,
        kind: PluginFaultKind,
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        domain: String,
        message: &str,
    ) {
        let kind_text = match kind {
            PluginFaultKind::ReadyTimeout => "READY_TIMEOUT",
            PluginFaultKind::PageStateTimeout => "PAGE_STATE_TIMEOUT",
        };
        self.logger.log_system(
            "error",
            Some(&workspace_id),
            Some(&plugin_id),
            "plugin.fault",
            kind_text,
            Some(message),
        );
        let sender = {
            let guard = match self.fault_sender.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.clone()
        };
        if let Some(sender) = sender {
            let _ = sender.send(PluginFault {
                kind,
                workspace_id,
                plugin_id,
                domain,
                message: message.to_string(),
            });
        }
    }

    /// 向指定页面连接投递一条已编码的二进制帧。
    pub fn send_frame(&self, connection: PageConnectionId, bytes: Vec<u8>) -> bool {
        let sender = {
            let connections = match self.connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match connections.get(&connection) {
                Some(handle) => handle.sender.clone(),
                None => return false,
            }
        };
        sender.send(bytes).is_ok()
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
