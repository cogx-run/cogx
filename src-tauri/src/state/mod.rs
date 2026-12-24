//! Web 服务层状态：在 Core 运行时之外，只保留传输与平台适配需要的字段。
//!
//! 领域状态、规则与内存令牌表都在 `cogx_core::runtime::CoreRuntime`；
//! `ServerState` 通过 `Deref` 暴露 Core 运行时，方便 Web 服务层读取状态与调用领域方法。

use std::ops::Deref;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;

use tauri::AppHandle;

pub use cogx_core::runtime::state::{
    BatchItem, BatchQueue, ConnectionHandle, ConnectionService, CoreRuntime, CoreRuntimeConfig,
    DialogService, HostConnection, LimitService, PluginAsset, PluginResourceService,
    RegisteredInstance, WakePlacement, WorkspaceService,
};
pub use cogx_core::runtime::workspace::WakeOptions;
pub use cogx_core::runtime::workspace::WorkspaceRuntime;

/// Web 服务层状态：Core 运行时 + 本地服务资源与 Tauri 句柄。
pub struct ServerState {
    /// Core 运行时：领域状态、规则与内存令牌表。
    pub core: Arc<CoreRuntime>,
    /// 本地服务实际监听端口。
    pub(crate) port: u16,
    /// 宿主页静态资源根目录：随当前 UI 热切换。
    pub(crate) host_root: RwLock<PathBuf>,
    /// 插件注入脚本内容。
    pub(crate) inject_script: String,
    /// Weblet 的 IPC 注入脚本内容。
    pub(crate) ipc_inject_script: String,
    /// 源码导入上传缓存根目录。
    pub(crate) import_root: PathBuf,
    /// 全局缓存根目录。
    pub(crate) cache_root: PathBuf,
    /// 上传会话 `meta.json` 读改写锁。
    pub(crate) upload_meta_lock: Mutex<()>,
    /// Tauri 应用句柄；测试或无窗口环境为空。
    pub(crate) app_handle: Option<AppHandle>,
    /// 启动阶段 UI 校验失败时的提示文本，由启动流程弹出系统提示。
    pub(crate) startup_notice: Mutex<Option<String>>,
}

impl Deref for ServerState {
    type Target = CoreRuntime;

    fn deref(&self) -> &CoreRuntime {
        &self.core
    }
}

impl ServerState {
    /// 读取当前 UI 静态资源根目录快照。
    pub(crate) fn host_root(&self) -> PathBuf {
        self.host_root
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// 切换当前 UI 静态资源根目录。
    pub(crate) fn set_host_root(&self, root: PathBuf) {
        let mut guard = self
            .host_root
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = root;
    }

    /// 取出启动阶段的 UI 校验提示；只能取一次。
    pub fn take_startup_notice(&self) -> Option<String> {
        let mut guard = self
            .startup_notice
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.take()
    }
}
