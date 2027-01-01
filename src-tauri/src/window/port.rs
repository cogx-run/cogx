//! Tauri 窗口端口实现：把 Core 运行时的窗口/平台副作用请求转给 Tauri 窗口层。

use cogx_core::contract::SoloWindowState;
use cogx_core::identity::SoloWindowRuntime;
use cogx_core::runtime::WindowPort;
use cogx_core::runtime::WindowRequest;
use tauri::AppHandle;
use tokio::sync::mpsc::UnboundedSender;

use super::solo::apply_solo_appearance;
use super::solo::persist_solo_state;
use super::solo::set_solo_devtools;

/// Tauri 窗口端口：持有可选的 Tauri 应用句柄与窗口请求发送端，测试环境可为空。
#[derive(Clone)]
pub struct TauriWindowPort {
    app: Option<AppHandle>,
    window_requests: Option<UnboundedSender<WindowRequest>>,
}

impl TauriWindowPort {
    /// 用 Tauri 应用句柄与窗口请求发送端创建端口；无窗口环境传 None。
    pub fn new(
        app: Option<AppHandle>,
        window_requests: Option<UnboundedSender<WindowRequest>>,
    ) -> Self {
        Self {
            app,
            window_requests,
        }
    }
}

impl WindowPort for TauriWindowPort {
    fn has_window_layer(&self) -> bool {
        self.app.is_some()
    }

    fn can_request_window(&self) -> bool {
        self.app.is_some() || self.window_requests.is_some()
    }

    fn request_window(&self, request: WindowRequest) {
        if let Some(sender) = &self.window_requests {
            let _ = sender.send(request);
        }
    }

    fn apply_solo_appearance(&self, runtime: &SoloWindowRuntime, state: &SoloWindowState) {
        if let Some(app) = self.app.as_ref() {
            apply_solo_appearance(app, runtime, state);
        }
    }

    fn persist_solo_state(&self, runtime: &SoloWindowRuntime) {
        if let Some(app) = self.app.as_ref() {
            persist_solo_state(app, runtime);
        }
    }

    fn set_solo_devtools(&self, runtime: &SoloWindowRuntime, open: bool) -> anyhow::Result<()> {
        let app = self
            .app
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("window layer is unavailable"))?;
        set_solo_devtools(app, runtime, open)
    }

    fn remove_webview_profile(
        &self,
        profile: [u8; 16],
        on_done: Box<dyn FnOnce(anyhow::Result<()>) + Send>,
    ) {
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = (self, profile);
            on_done(Ok(()));
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let Some(app) = self.app.clone() else {
                on_done(Ok(()));
                return;
            };
            tauri::async_runtime::spawn(async move {
                let result = app
                    .remove_profile(profile)
                    .await
                    .map_err(anyhow::Error::from);
                on_done(result);
            });
        }
    }
}
