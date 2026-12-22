//! Core 运行时端口：把窗口与平台副作用从领域逻辑里隔离出去。
//!
//! Core 只定义端口，具体实现由 `src-tauri` 的窗口/平台适配层提供；测试环境使用空实现。

use crate::contract::SoloWindowState;

/// 窗口与平台副作用端口。
///
/// 领域运行时需要窗口操作（打开/聚焦/外观/开发者工具）和平台清理（站点数据 profile）时，
/// 只调用这里的方法，不直接接触 Tauri 或具体窗口实现。
pub trait WindowPort: Send + Sync {
    /// 当前是否接入了真实窗口层；测试或无窗口环境返回 false。
    fn has_window_layer(&self) -> bool {
        false
    }

    /// 读取 Solo/Weblet 窗口的实时状态；窗口不存在时返回 None。
    fn live_solo_state(&self, _domain: &str) -> Option<SoloWindowState> {
        None
    }

    /// 把外观变化实时应用到已存在的 Solo/Weblet 窗口；无窗口时静默跳过。
    fn apply_solo_appearance(&self, _domain: &str, _state: &SoloWindowState) {}

    /// 把 Solo/Weblet 窗口拉回主显示器中央并返回最新窗口状态。
    fn center_solo_window(&self, _domain: &str) -> anyhow::Result<SoloWindowState> {
        Err(anyhow::anyhow!("window layer is unavailable"))
    }

    /// 打开或关闭 Solo/Weblet 窗口的开发者工具。
    fn set_solo_devtools(&self, _domain: &str, _open: bool) -> anyhow::Result<()> {
        Err(anyhow::anyhow!("window layer is unavailable"))
    }

    /// 查询 Solo/Weblet 窗口开发者工具是否打开。
    fn is_solo_devtools_open(&self, _domain: &str) -> bool {
        false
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
