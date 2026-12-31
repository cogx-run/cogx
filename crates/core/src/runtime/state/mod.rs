//! 宿主共享状态：内存令牌表、连接订阅、工作区运行时、插件资源、限流、弹窗与日志。
//!
//! 按职责拆分：`tokens`（令牌与实例生命周期）、`connections`（连接/宿主作用域/订阅/页面可见性）、
//! `workspace_service`（工作区登记与运行时）、`plugin_resources`（插件资源与内存统计）、
//! `limits`（限流与 fetch 并发闸门）、`dialogs`（通知/确认/故障）、`host_events`（宿主事件广播）；
//! 单元测试在 `tests` 子模块中维护。

mod admission;
mod appearance;
mod batch;
mod connections;
mod dialogs;
mod fault;
mod fetch_limits;
mod host_events;
mod language;
mod launcher;
mod limits;
mod memory;
pub mod notify;
mod permissions;
pub mod plugin_config;
mod plugin_resources;
mod shortcuts;
mod solo;
mod theme_schedule;
mod tokens;
mod workspace_explorer;
mod workspace_service;
mod workspace_tabs;
mod workspace_tabs_restore;

pub use admission::RequestAdmission;
pub use batch::BatchItem;
pub use batch::PluginStopScope;
pub use batch::WakePlacement;
pub use dialogs::DialogService;
pub use fetch_limits::FetchGate;
pub use fetch_limits::FetchPermit;
pub use limits::LimitService;
pub use plugin_resources::PluginResourceService;
pub use workspace_service::WorkspaceService;
pub use workspace_service::WorkspaceWindowPhase;

use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::runtime::actor::CoreHandle;
use crate::runtime::actor::WeakCoreHandle;

use crate::GlobalSettingsStore;
use crate::MountSourceRegistry;
use crate::TokenTable;
use crate::WallpaperSlotsStore;
use crate::contract::PageConnectionId;
use crate::contract::PluginFault;
use crate::contract::PluginFaultKind;
use crate::contract::PluginId;
use crate::contract::PluginMeta;

use crate::contract::WorkspaceId;
use tokio::sync::mpsc::UnboundedSender;

pub use tokens::RegisteredInstance;

use crate::lock_recover;
use crate::logs::JsonlLogger;
use crate::runtime::ports::ClockPort;
use crate::runtime::ports::EventSink;
use crate::runtime::ports::MetricsPort;
use crate::runtime::ports::WindowPort;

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

/// Core 运行时构造配置：由 Web 服务层或测试装配。
pub struct CoreRuntimeConfig {
    /// 内存令牌表。
    pub tokens: TokenTable,
    /// 页面连接服务。
    pub connections: ConnectionService,
    /// 插件页面状态同步间隔（毫秒）。
    pub state_sync_interval_ms: u64,
    /// 故障事件出口。
    pub fault_sender: Option<UnboundedSender<PluginFault>>,
    /// 工作区状态服务。
    pub workspace: WorkspaceService,
    /// 插件运行资源服务。
    pub plugin_resources: PluginResourceService,
    /// 内置插件源码根目录。
    pub built_in_root: PathBuf,
    /// JSONL 日志写入器。
    pub logger: JsonlLogger,
    /// 宿主计时服务。
    pub timers: Option<Arc<crate::runtime::timer::TimerService>>,
    /// 连续时钟与本地时间端口。
    pub clock: Arc<dyn ClockPort>,
    /// 全局设置存储。
    pub settings: GlobalSettingsStore,
    /// 启动时是否打开控制中心。
    pub startup_show_control: bool,
    /// 限流状态集合。
    pub limits: LimitService,
    /// 宿主弹窗状态。
    pub dialogs: DialogService,
    /// 全局挂载源登记表。
    pub mount_sources: Arc<MountSourceRegistry>,
    /// 全局启动器存储。
    pub launchers: crate::launcher::LauncherStore,
    /// 控制中心尚未连接时暂存的插件面板定位请求。
    pub pending_settings_open: Option<serde_json::Value>,
    /// 窗口与平台副作用端口。
    pub window_port: Arc<dyn WindowPort>,
    /// 平台指标端口。
    pub metrics_port: Arc<dyn MetricsPort>,
    /// 事件与注入投递端口。
    pub event_sink: Arc<dyn EventSink>,
}

/// Core 运行时：领域状态、规则与平台无关的编排都在这里。
///
/// 字段只在 Core 内部可见；Web 服务层通过访问器读取状态，
/// 不直接操作内部容器，避免跨层改状态。
pub struct CoreRuntime {
    pub(crate) tokens: Mutex<TokenTable>,
    pub(crate) connections: ConnectionService,
    pub(crate) state_sync_interval_ms: u64,
    pub(crate) fault_sender: Mutex<Option<UnboundedSender<PluginFault>>>,
    pub(crate) workspace: WorkspaceService,
    pub(crate) plugin_resources: PluginResourceService,
    pub(crate) built_in_root: PathBuf,
    pub(crate) logger: Arc<JsonlLogger>,
    pub(crate) timers: Option<Arc<crate::runtime::timer::TimerService>>,
    pub(crate) clock: Arc<dyn ClockPort>,
    pub(crate) settings: GlobalSettingsStore,
    pub(crate) startup_show_control: AtomicBool,
    pub(crate) limits: LimitService,
    pub(crate) dialogs: DialogService,
    pub(crate) mount_sources: Arc<MountSourceRegistry>,
    /// 全局启动器存储：由 Core 线程单写者维护。
    pub(crate) launchers: Mutex<crate::launcher::LauncherStore>,
    pub(crate) pending_settings_open: Mutex<Option<serde_json::Value>>,
    pub(crate) window_port: Arc<dyn WindowPort>,
    pub(crate) metrics_port: Arc<dyn MetricsPort>,
    pub(crate) event_sink: Arc<dyn EventSink>,
    /// 主题预览色阶缓存：按主题目录与 common.css 指纹复用解析结果。
    pub(crate) theme_preview_cache: crate::theme::ThemePreviewCache,
    /// 全局壁纸槽位存储（`~/.cogx_global/wallpaper.json`）。
    pub(crate) wallpaper_slots: Mutex<WallpaperSlotsStore>,
    /// 全局快捷键绑定存储（`~/.cogx_global/shortcuts.json`）。
    pub(crate) shortcuts: Mutex<crate::shortcut::ShortcutStore>,
    /// 插件实例启动代际计数器：每次启动/原地重启取新值。
    pub(crate) launch_counter: AtomicU64,
    /// Core 句柄弱引用：由 Core 线程装配，供运行时内部安排延迟任务。
    pub(crate) self_handle: Mutex<Option<WeakCoreHandle>>,
}

impl CoreRuntime {
    /// 用配置构造 Core 运行时。
    pub fn new(config: CoreRuntimeConfig) -> Self {
        let global_dir = config.settings.path().parent().map(Path::to_path_buf);
        let wallpaper_path = global_dir
            .as_ref()
            .map(|parent| parent.join("wallpaper.json"))
            .unwrap_or_else(|| PathBuf::from("wallpaper.json"));
        let shortcuts_path = global_dir
            .as_ref()
            .map(|parent| parent.join("shortcuts.json"))
            .unwrap_or_else(|| PathBuf::from("shortcuts.json"));
        Self {
            tokens: Mutex::new(config.tokens),
            connections: config.connections,
            state_sync_interval_ms: config.state_sync_interval_ms,
            fault_sender: Mutex::new(config.fault_sender),
            workspace: config.workspace,
            plugin_resources: config.plugin_resources,
            built_in_root: config.built_in_root,
            logger: Arc::new(config.logger),
            timers: config.timers,
            clock: config.clock,
            settings: config.settings,
            startup_show_control: AtomicBool::new(config.startup_show_control),
            limits: config.limits,
            dialogs: config.dialogs,
            mount_sources: config.mount_sources,
            launchers: Mutex::new(config.launchers),
            pending_settings_open: Mutex::new(config.pending_settings_open),
            window_port: config.window_port,
            metrics_port: config.metrics_port,
            event_sink: config.event_sink,
            theme_preview_cache: crate::theme::ThemePreviewCache::default(),
            wallpaper_slots: Mutex::new(WallpaperSlotsStore::load(wallpaper_path)),
            shortcuts: Mutex::new(crate::shortcut::ShortcutStore::load(shortcuts_path)),
            launch_counter: AtomicU64::new(0),
            self_handle: Mutex::new(None),
        }
    }

    /// 取下一个实例启动代际编号。
    pub fn next_launch_id(&self) -> u64 {
        self.launch_counter.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 装配 Core 句柄弱引用；只在 `CoreHandle::spawn` 的 Core 线程启动时调用一次。
    pub(crate) fn attach_self_handle(&self, handle: WeakCoreHandle) {
        let mut slot = lock_recover(&self.self_handle);
        *slot = Some(handle);
    }

    /// 取当前 Core 句柄；未接入 Core 线程（直接构造的测试实例）时返回 None。
    pub fn self_handle(&self) -> Option<CoreHandle> {
        let guard = lock_recover(&self.self_handle);
        guard.as_ref().and_then(|weak| weak.upgrade())
    }

    /// 安排一项延迟任务进入 Core 线程队列；未接入 Core 线程时忽略。
    pub fn schedule_after<F>(&self, delay: Duration, job: F)
    where
        F: FnOnce(&mut CoreRuntime) + Send + 'static,
    {
        let Some(handle) = self.self_handle() else {
            return;
        };
        let _ = handle.schedule_after(delay, job);
    }

    /// 只读访问内存令牌表：统一处理锁中毒，Web 服务层不直接接触互斥锁。
    pub fn with_tokens<R>(&self, f: impl FnOnce(&TokenTable) -> R) -> R {
        let guard = crate::lock_recover(&self.tokens);
        f(&guard)
    }

    /// 可变访问内存令牌表：供连接登记、就绪切换与令牌状态更新使用。
    pub fn with_tokens_mut<R>(&self, f: impl FnOnce(&mut TokenTable) -> R) -> R {
        let mut guard = crate::lock_recover(&self.tokens);
        f(&mut guard)
    }

    /// 页面连接服务。
    pub fn connections(&self) -> &ConnectionService {
        &self.connections
    }

    /// 工作区状态服务。
    pub fn workspace(&self) -> &WorkspaceService {
        &self.workspace
    }

    /// 插件运行资源服务。
    pub fn plugin_resources(&self) -> &PluginResourceService {
        &self.plugin_resources
    }

    /// 日志写入器。
    pub fn logger(&self) -> &JsonlLogger {
        &self.logger
    }

    /// 宿主计时服务。
    pub fn timers(&self) -> &Option<Arc<crate::runtime::timer::TimerService>> {
        &self.timers
    }

    /// 连续时钟与本地时间端口。
    pub fn clock(&self) -> &Arc<dyn ClockPort> {
        &self.clock
    }

    /// 全局设置存储。
    pub fn settings(&self) -> &GlobalSettingsStore {
        &self.settings
    }

    /// 全局挂载源登记表。
    pub fn mount_sources(&self) -> &Arc<MountSourceRegistry> {
        &self.mount_sources
    }

    /// 内置插件源码根目录。
    pub fn built_in_root(&self) -> &Path {
        &self.built_in_root
    }

    /// 插件页面状态同步间隔（毫秒）。
    pub fn state_sync_interval_ms(&self) -> u64 {
        self.state_sync_interval_ms
    }

    /// 平台指标端口。
    pub fn metrics_port(&self) -> &Arc<dyn MetricsPort> {
        &self.metrics_port
    }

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
        tokio::sync::mpsc::Sender<Vec<u8>>,
        tokio::sync::mpsc::Receiver<Vec<u8>>,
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

    /// 当前配置是否可以向窗口层发送请求（测试或无窗口环境为 false）。
    pub fn has_window_layer(&self) -> bool {
        self.window_port.can_request_window()
    }

    /// 清理一条连接上的全部运行时记录：宿主登记、连接句柄、订阅、心跳、定时器与实例连接。
    pub fn cleanup_connection(&self, connection_id: PageConnectionId) {
        self.remove_host_connection(connection_id);
        if let Some(timers) = &self.timers {
            timers.clear_connection(connection_id);
        }
        self.connections.remove_runtime(connection_id);
        {
            let mut tokens = lock_recover(&self.tokens);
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
            PluginFaultKind::PageStateTimeout => "PAGE_STATE_TIMEOUT",
            PluginFaultKind::PageLoadFailed => "PAGE_LOAD_FAILED",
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
            let guard = lock_recover(&self.fault_sender);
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

    /// 向指定页面连接投递一条已编码的二进制帧；队列满或连接已关闭时记 warn 并返回 false。
    pub fn send_frame(&self, connection: PageConnectionId, bytes: Vec<u8>) -> bool {
        let sent = self.connections.send_frame(connection, bytes);
        if !sent {
            self.logger.log_system(
                "warn",
                None,
                None,
                "connection.push",
                "DROPPED",
                Some(format!("connection={}", connection.0).as_str()),
            );
        }
        sent
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
pub(crate) mod tests;
