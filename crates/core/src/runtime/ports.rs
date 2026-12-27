//! Core 运行时端口：把窗口与平台副作用从领域逻辑里隔离出去。
//!
//! Core 只定义端口，具体实现由 `src-tauri` 的窗口/平台适配层提供；测试环境使用空实现。

use std::time::Instant;
use std::time::SystemTime;

use serde_json::Value;

use crate::contract::PluginId;
use crate::contract::SoloWindowState;
use crate::contract::WorkspaceId;
use crate::identity::SoloWindowRuntime;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;

/// 窗口与平台副作用端口。
///
/// 领域运行时需要窗口操作（打开/聚焦/外观/开发者工具）和平台清理（站点数据 profile）时，
/// 只调用这里的方法，不直接接触 Tauri 或具体窗口实现。
pub trait WindowPort: Send + Sync {
    /// 当前是否接入了真实窗口层；测试或无窗口环境返回 false。
    fn has_window_layer(&self) -> bool {
        false
    }

    /// 当前是否可以向窗口层发送窗口请求；测试或无窗口环境返回 false。
    fn can_request_window(&self) -> bool {
        self.has_window_layer()
    }

    /// 向窗口层发送一条窗口操作请求；无窗口环境忽略。
    fn request_window(&self, _request: WindowRequest) {}

    /// 把外观变化实时应用到已存在的 Solo/Weblet 窗口；无窗口时静默跳过。
    ///
    /// 只做非阻塞的窗口设置调用，入参携带窗口运行态，避免窗口层回调 Core 造成同线程重入。
    fn apply_solo_appearance(&self, _runtime: &SoloWindowRuntime, _state: &SoloWindowState) {}

    /// 在删除插件令牌前把 Solo/Weblet 窗口的最新状态落盘；无窗口层或缓存缺失时静默跳过。
    ///
    /// 只读写窗口层缓存与状态文件，不回调 Core，可在 Core 线程安全调用。
    fn persist_solo_state(&self, _runtime: &SoloWindowRuntime) {}

    /// 打开或关闭 Solo/Weblet 窗口的开发者工具。
    fn set_solo_devtools(&self, _runtime: &SoloWindowRuntime, _open: bool) -> anyhow::Result<()> {
        Err(anyhow::anyhow!("window layer is unavailable"))
    }

    /// 在后台清理 Weblet 站点数据 profile；完成后通过回调返回结果。
    fn remove_webview_profile(
        &self,
        _profile: [u8; 16],
        on_done: Box<dyn FnOnce(anyhow::Result<()>) + Send>,
    ) {
        on_done(Ok(()));
    }
}

/// 空窗口端口：测试与无窗口环境使用，所有窗口操作都静默降级。
#[derive(Debug, Default)]
pub struct NoopWindowPort;

impl WindowPort for NoopWindowPort {}

/// 连续时钟端口：把系统休眠时间也算进去的计时基准。
pub trait ClockPort: Send + Sync {
    /// 返回连续时钟毫秒值；只用于计算时间差，绝对值没有业务含义。
    fn continuous_now_ms(&self) -> u64;

    /// 返回指定墙上时刻在本地时区的当日分钟数（0..1440）；默认按 UTC 计算。
    fn local_minute_of_day(&self, now_ms: i64) -> u16 {
        crate::time::utc_minute_of_day(now_ms)
    }
}

/// 零 FFI 回退时钟：单调时钟与墙上时钟各取一个差值，取较大者近似包含休眠时长。
#[derive(Debug, Default)]
pub struct FallbackClockPort;

impl ClockPort for FallbackClockPort {
    fn continuous_now_ms(&self) -> u64 {
        use std::sync::OnceLock;

        struct FallbackClock {
            origin: Instant,
            wall_origin: SystemTime,
        }
        static CLOCK: OnceLock<FallbackClock> = OnceLock::new();
        let clock = CLOCK.get_or_init(|| FallbackClock {
            origin: Instant::now(),
            wall_origin: SystemTime::now(),
        });
        let monotonic = u64::try_from(clock.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        let wall = match SystemTime::now().duration_since(clock.wall_origin) {
            Ok(duration) => u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
            Err(_) => monotonic,
        };
        monotonic.max(wall)
    }
}

/// 平台指标端口：进程内存等平台相关读数，实现留在平台适配层。
pub trait MetricsPort: Send + Sync {
    /// 当前平台是否支持插件级内存估算。
    fn plugin_memory_supported(&self) -> bool {
        false
    }

    /// 进程树当前内存字节数；不支持或读取失败返回 None。
    fn process_tree_memory_bytes(&self) -> Option<u64> {
        None
    }

    /// 当前 CogX 进程内存字节数；不支持或读取失败返回 None。
    fn current_process_memory_bytes(&self) -> Option<u64> {
        None
    }
}

/// 空指标端口：测试与不支持平台使用。
#[derive(Debug, Default)]
pub struct NoopMetricsPort;

impl MetricsPort for NoopMetricsPort {}

/// 事件与注入投递端口：Core 决定事件语义与接收范围，Web 服务层负责编码与发送。
pub trait EventSink: Send + Sync {
    /// 向符合作用域的宿主页面连接广播事件。
    fn broadcast_host_event(&self, core: &CoreRuntime, event: &str, data: Value);
    /// 向指定运行实例的页面连接推送事件。
    fn push_plugin_event_to_instance(
        &self,
        core: &CoreRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        event: &str,
        data: Value,
    );
    /// 向全部运行中的插件页面连接广播宿主保留事件。
    fn broadcast_plugin_event(&self, core: &CoreRuntime, event: &str, data: Value);
    /// 导航栏开关变化后向运行实例推送注入挂载或卸载。
    fn push_injection_change(
        &self,
        core: &CoreRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        enabled: bool,
    );
    /// 主题切换后向对应工作区或控制中心的插件页面推送最新导航栏样式。
    fn push_theme_change(&self, _core: &CoreRuntime, _workspace_id: Option<&WorkspaceId>) {}
}

/// 空事件端口：测试环境使用，所有投递静默丢弃。
#[derive(Debug, Default)]
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn broadcast_host_event(&self, _core: &CoreRuntime, _event: &str, _data: Value) {}

    fn push_plugin_event_to_instance(
        &self,
        _core: &CoreRuntime,
        _workspace_id: &WorkspaceId,
        _plugin_id: &PluginId,
        _event: &str,
        _data: Value,
    ) {
    }

    fn broadcast_plugin_event(&self, _core: &CoreRuntime, _event: &str, _data: Value) {}

    fn push_injection_change(
        &self,
        _core: &CoreRuntime,
        _workspace_id: &WorkspaceId,
        _plugin_id: &PluginId,
        _enabled: bool,
    ) {
    }
}
