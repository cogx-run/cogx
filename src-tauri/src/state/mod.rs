//! Web 服务层状态：在 Core 运行时之外，只保留传输与平台适配需要的字段。
//!
//! 领域状态、规则与内存令牌表都在 `cogx_core::runtime::CoreRuntime`，由 Core 线程独占；
//! `ServerState` 只持有 `CoreHandle` 句柄，所有 Core 读写都通过命令队列排队执行。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;

use tauri::AppHandle;

use cogx_core::MountSourceRegistry;
use cogx_core::contract::WorkspaceId;
use cogx_core::lock_recover;
use cogx_core::logs::JsonlLogger;
use cogx_core::read_recover;
pub use cogx_core::runtime::CoreHandle;
use cogx_core::runtime::ports::MetricsPort;
pub use cogx_core::runtime::state::{
    BatchItem, ConnectionHandle, ConnectionService, CoreRuntime, CoreRuntimeConfig, DialogService,
    FetchGate, FetchPermit, HostConnection, LimitService, PluginAsset, PluginResourceService,
    RegisteredInstance, WakePlacement, WorkspaceService,
};
use cogx_core::runtime::timer::TimerService;
pub use cogx_core::runtime::workspace::WakeOptions;
pub use cogx_core::runtime::workspace::WorkspaceRuntime;
use cogx_core::time::now_unix_ms;
use cogx_core::write_recover;

use crate::server::frame_log::InvalidFrameLimiter;

/// 控制中心主题上下文：当前全域切换器所在域与工作区。
#[derive(Debug, Clone)]
pub struct ControlThemeContext {
    /// 当前域：`global` / `workshop` / `workspace`。
    pub domain: String,
    /// 当前选中的工作区短 ID；非工作区域为空。
    pub workspace_id: Option<WorkspaceId>,
}

impl Default for ControlThemeContext {
    fn default() -> Self {
        Self {
            domain: "global".to_string(),
            workspace_id: None,
        }
    }
}

impl ControlThemeContext {
    /// 当前生效的主题工作区：仅工作区域且有选中工作区时返回。
    pub fn effective_workspace(&self) -> Option<&WorkspaceId> {
        if self.domain == "workspace" {
            self.workspace_id.as_ref()
        } else {
            None
        }
    }

    /// 更新当前域与工作区；返回上下文是否发生变化。
    pub fn update(&mut self, domain: String, workspace_id: Option<WorkspaceId>) -> bool {
        if self.domain == domain && self.workspace_id == workspace_id {
            return false;
        }
        self.domain = domain;
        self.workspace_id = workspace_id;
        true
    }
}

/// Web 服务层状态：Core 句柄 + 本地服务资源与 Tauri 句柄。
pub struct ServerState {
    /// Core 单写者句柄：领域操作全部排队到 Core 线程执行。
    pub core: CoreHandle,
    /// 本地服务实际监听端口。
    pub(crate) port: u16,
    /// 宿主页静态资源根目录：随当前 UI 热切换。
    pub(crate) host_root: RwLock<PathBuf>,
    /// CogX 基础样式内容（从随包资源 `themes/cogx-base.css` 读取），供一般插件页默认加载。
    pub(crate) base_style: String,
    /// 插件注入脚本内容。
    pub(crate) inject_script: String,
    /// Weblet 的 IPC 注入脚本内容。
    pub(crate) ipc_inject_script: String,
    /// 源码导入上传缓存根目录。
    pub(crate) import_root: PathBuf,
    /// 全局缓存根目录。
    pub(crate) cache_root: PathBuf,
    /// 内置 AI 助手文档目录（随包资源 `assets/doc`）。
    pub(crate) docs_root: PathBuf,
    /// 插件类型声明 `plugin-api/cogx.d.ts` 的路径（随包资源目录下，AI 助手页下载时复制到系统下载目录）。
    pub(crate) types_path: PathBuf,
    /// Tauri 应用句柄；测试或无窗口环境为空。
    pub(crate) app_handle: Option<AppHandle>,
    /// 启动阶段 UI 校验失败时的提示文本，由启动流程弹出系统提示。
    pub(crate) startup_notice: Mutex<Option<String>>,
    /// 非法帧日志限频状态：同一事件 60 秒窗口内只记首条并累计抑制条数。
    pub(crate) invalid_frame_logs: Mutex<InvalidFrameLimiter>,
    /// 控制中心主题上下文：控制中心切域时由前端上报，主题推送按它选择主题来源。
    pub(crate) control_theme_context: Arc<Mutex<ControlThemeContext>>,
    /// 全局快捷键运行时冲突：保存合法但系统注册失败的行。
    pub(crate) shortcut_conflicts: Mutex<Vec<cogx_core::contract::ShortcutConflictView>>,
}

impl ServerState {
    /// 日志器：独立写线程运行，直接共享给传输与窗口层。
    pub fn logger(&self) -> Arc<JsonlLogger> {
        self.core.logger()
    }

    /// 计时服务；未启用时返回 None。
    pub fn timers(&self) -> Option<Arc<TimerService>> {
        self.core.timers()
    }

    /// 全局挂载源登记表。
    pub fn mount_sources(&self) -> Arc<MountSourceRegistry> {
        self.core.mount_sources()
    }

    /// 平台指标端口。
    pub fn metrics_port(&self) -> Arc<dyn MetricsPort> {
        self.core.metrics_port()
    }

    /// 刷出日志写线程队列；日志查询、测试读取日志文件前使用。
    pub fn flush_logs(&self) {
        self.logger().flush();
    }

    /// 读取当前 UI 静态资源根目录快照。
    pub(crate) fn host_root(&self) -> PathBuf {
        read_recover(&self.host_root).clone()
    }

    /// 切换当前 UI 静态资源根目录。
    pub(crate) fn set_host_root(&self, root: PathBuf) {
        let mut guard = write_recover(&self.host_root);
        *guard = root;
    }

    /// 取出启动阶段的 UI 校验提示；只能取一次。
    pub fn take_startup_notice(&self) -> Option<String> {
        let mut guard = lock_recover(&self.startup_notice);
        guard.take()
    }

    /// 读取全局快捷键运行时冲突状态快照。
    pub(crate) fn shortcut_conflicts(&self) -> Vec<cogx_core::contract::ShortcutConflictView> {
        lock_recover(&self.shortcut_conflicts).clone()
    }

    /// 替换全局快捷键运行时冲突状态。
    pub(crate) fn set_shortcut_conflicts(
        &self,
        conflicts: Vec<cogx_core::contract::ShortcutConflictView>,
    ) {
        let mut guard = lock_recover(&self.shortcut_conflicts);
        *guard = conflicts;
    }

    /// 记录一条非法帧日志；同一事件 60 秒窗口内只落盘首条，窗口切换时补上被抑制条数。
    pub(crate) fn log_invalid_frame(&self, event: &str, result: &str, message: &str) {
        let output = {
            let mut limiter = lock_recover(&self.invalid_frame_logs);
            limiter.record(event, message, now_unix_ms())
        };
        if let Some(output) = output {
            self.logger()
                .log_system("warn", None, None, event, result, Some(output.as_str()));
        }
    }
}

/// 记录一次 Core 阻塞调用的失败；用于窗口关闭等无法向上传播错误的场景。
pub(crate) fn log_core_call_failure(server: &ServerState, event: &str, error: &anyhow::Error) {
    let message = error.to_string();
    server.logger().log_system(
        "warn",
        None,
        None,
        event,
        "INTERNAL",
        Some(message.as_str()),
    );
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::ControlThemeContext;
    use cogx_core::contract::WorkspaceId;

    // 覆盖：只有 workspace 域且带工作区时主题生效；重复上报同一上下文返回未变化。
    #[test]
    fn control_theme_context_tracks_effective_workspace() -> anyhow::Result<()> {
        let mut context = ControlThemeContext::default();
        assert!(context.effective_workspace().is_none());
        let workspace = WorkspaceId::parse("w-00")?;
        assert!(context.update("global".to_string(), Some(workspace.clone())));
        assert!(context.effective_workspace().is_none());
        assert!(!context.update("global".to_string(), Some(workspace.clone())));
        assert!(context.update("workspace".to_string(), Some(workspace.clone())));
        assert_eq!(context.effective_workspace(), Some(&workspace));
        assert!(!context.update("workspace".to_string(), Some(workspace.clone())));
        assert!(context.update("workshop".to_string(), None));
        assert!(context.effective_workspace().is_none());
        Ok(())
    }
}
