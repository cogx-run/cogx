//! 宿主共享状态：内存令牌表、连接订阅、工作区运行时、插件资源、限流、弹窗与日志。
//!
//! 按职责拆分：`tokens`（令牌与实例生命周期）、`connections`（连接/宿主作用域/订阅/页面可见性）、
//! `workspace_service`（工作区登记与运行时）、`plugin_resources`（插件资源与内存统计）、
//! `limits`（限流与 fetch 并发闸门）、`dialogs`（通知/确认/故障）、`host_events`（宿主事件广播）；
//! 单元测试在 `tests` 子模块中维护。

mod batch;
mod connections;
mod dialogs;
mod fault;
mod fetch_limits;
mod host_events;
mod language;
mod limits;
mod memory;
pub mod notify;
pub mod plugin_config;
mod plugin_resources;
mod solo;
mod tokens;
mod workspace_service;

pub use batch::BatchItem;
pub use batch::BatchQueue;
pub use batch::WakePlacement;
pub use dialogs::DialogService;
pub use limits::LimitService;
pub use plugin_resources::PluginResourceService;
pub use workspace_service::WorkspaceService;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use crate::GlobalSettingsStore;
use crate::MountSourceRegistry;
use crate::TokenTable;
use crate::contract::PageConnectionId;
use crate::contract::PluginFault;
use crate::contract::PluginFaultKind;
use crate::contract::PluginId;
use crate::contract::PluginMeta;
use crate::contract::UiLabels;
use crate::contract::WorkspaceId;
use tokio::sync::mpsc::UnboundedSender;

pub use tokens::RegisteredInstance;

use crate::logs::JsonlLogger;
use crate::runtime::ports::WindowPort;
use crate::runtime::window_request::WindowRequest;

pub use connections::ConnectionHandle;
pub use connections::ConnectionService;
pub use connections::HostConnection;

/// 插件域对应的静态资源目录与 `index.html` 元数据。
#[derive(Debug, Clone)]
pub struct PluginAsset {
    /// 插件根目录，用于静态资源服务。
    pub directory: PathBuf,
    /// 扫描时解析好的元数据，直接写入引导数据。
    pub meta: PluginMeta,
}

/// Core 运行时：领域状态、规则与平台无关的编排都在这里。
///
/// 字段对 Web 服务层可见，是为了让适配层通过 `Deref` 读取状态；
/// 新代码应优先调用 `CoreRuntime` 的方法，不要直接改内部容器。
pub struct CoreRuntime {
    /// 内存令牌表：以令牌为键统一管理宿主窗口与插件实例的身份、生命周期与授权快照。
    pub tokens: Mutex<TokenTable>,
    /// 页面连接服务：连接句柄、宿主连接作用域、事件订阅总线与页面可见性状态。
    pub connections: ConnectionService,
    /// 下发给插件页面的状态同步间隔（毫秒）；为 0 表示不要求周期同步。
    pub state_sync_interval_ms: u64,
    /// 故障事件出口；窗口层监听后弹窗让用户选择关闭/重启。
    pub fault_sender: Mutex<Option<UnboundedSender<PluginFault>>>,
    /// 工作区状态服务：登记表、已打开运行时、统计缓存与批量启动队列。
    pub workspace: WorkspaceService,
    /// 插件运行资源服务：静态资源映射与内存统计。
    pub plugin_resources: PluginResourceService,
    /// 窗口操作请求出口；测试或无窗口环境下为空。
    pub window_requests: Mutex<Option<UnboundedSender<WindowRequest>>>,
    /// 新实例 ready 握手超时秒数；为 0 时不看护。
    pub ready_timeout_secs: u64,
    /// 随客户端打包的只读内置插件源码根目录。
    pub built_in_root: PathBuf,
    /// JSONL 日志写入器。
    pub logger: JsonlLogger,
    /// 宿主唯一计时服务；单元测试直接构造状态时可为空。
    pub timers: Option<Arc<crate::runtime::timer::TimerService>>,
    /// 全局设置存储（`settings.json`）。
    pub settings: GlobalSettingsStore,
    /// 前端下发的原生界面文案：托盘菜单与 Rust 创建的窗口标题。
    pub ui_labels: Mutex<UiLabels>,
    /// 启动流程计算出的“是否打开控制中心”标记，供窗口层初始化使用。
    pub startup_show_control: AtomicBool,
    /// 限流状态集合：API 窗口计数、通知超限提示去重/暂存与出网并发闸门。
    pub limits: LimitService,
    /// 宿主弹窗状态：通知点击记录、挂起确认、挂起故障与弹窗编号。
    pub dialogs: DialogService,
    /// 全局挂载源登记表。
    pub mount_sources: Arc<MountSourceRegistry>,
    /// 控制中心尚未连接时暂存的一次插件面板定位请求。
    pub pending_settings_open: Mutex<Option<serde_json::Value>>,
    /// 窗口与平台副作用端口；由 Web 服务层/平台适配层注入。
    pub window_port: Arc<dyn WindowPort>,
}

impl CoreRuntime {
    /// 刷出日志写线程队列；日志查询、测试读取日志文件前使用。
    pub fn flush_logs(&self) {
        self.logger.flush();
    }

    /// 生成下一个页面连接编号，从 1 开始单调递增。
    pub fn next_connection_id(&self) -> PageConnectionId {
        self.connections.next_connection_id()
    }

    /// 登记一条页面连接并返回发送通道；WS 与 IPC 传输层共用同一套连接编号与字节帧通道。
    pub fn register_connection(
        &self,
    ) -> (
        PageConnectionId,
        UnboundedSender<Vec<u8>>,
        tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    ) {
        self.connections.register()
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
    pub fn has_window_layer(&self) -> bool {
        if self.window_port.has_window_layer() {
            return true;
        }
        let guard = self
            .window_requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.is_some()
    }

    /// 清理一条连接上的全部运行时记录：宿主登记、连接句柄、订阅、心跳、定时器与实例连接。
    pub fn cleanup_connection(&self, connection_id: PageConnectionId) {
        self.remove_host_connection(connection_id);
        if let Some(timers) = &self.timers {
            timers.clear_connection(connection_id);
        }
        self.connections.remove_runtime(connection_id);
        {
            let mut tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            let guard = self
                .fault_sender
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        self.connections.send_frame(connection, bytes)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
