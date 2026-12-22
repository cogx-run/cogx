//! Web 服务层状态：在 Core 运行时之外，只保留传输与平台适配需要的字段。
//!
//! 领域状态、规则与内存令牌表都在 `cogx_core::runtime::CoreRuntime`；
//! `ServerState` 通过 `Deref` 暴露 Core 运行时，方便 Web 服务层读取状态与调用领域方法。

use std::ops::Deref;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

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
    /// 宿主页静态资源根目录。
    pub(crate) host_root: PathBuf,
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
}

impl Deref for ServerState {
    type Target = CoreRuntime;

    fn deref(&self) -> &CoreRuntime {
        &self.core
    }
}
