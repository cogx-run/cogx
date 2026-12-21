// 状态模块单元测试入口：共享测试夹具与按领域拆分的用例子模块。

use super::JsonlLogger;
use super::ServerState;
use cogx_core::GlobalSettingsStore;
use cogx_core::MountSourceRegistry;
use cogx_core::TokenTable;
use cogx_core::WorkspaceRegistry;
use cogx_core::identity::TokenIdentity;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

mod connections;
mod language;
mod limits;
mod runtime;
mod tokens;

// 组装最小 ServerState，避免单测启动真实网络与运行时；预签发控制中心窗口令牌。
fn create_state(log_root: PathBuf) -> anyhow::Result<ServerState> {
    let mut token_table = TokenTable::new();
    token_table.issue(TokenIdentity::control("control".to_string()))?;
    let registry_path = log_root.join("workspaces.json");
    let settings_path = registry_path_parent(&log_root);
    let cache_root = log_root.join("cache");
    let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
    Ok(ServerState {
        port: 51234,
        tokens: Mutex::new(token_table),
        connections: Default::default(),
        state_sync_interval_ms: 0,
        fault_sender: Mutex::new(None),
        workspace: crate::state::WorkspaceService::new(WorkspaceRegistry::load(registry_path)),
        plugin_resources: Default::default(),
        window_requests: Mutex::new(None),
        ready_timeout_secs: 0,
        host_root: PathBuf::new(),
        built_in_root: PathBuf::new(),
        inject_script: String::new(),
        ipc_inject_script: String::new(),
        import_root: PathBuf::new(),
        upload_meta_lock: Mutex::new(()),
        logger: JsonlLogger::new(log_root),
        timers: None,
        settings: GlobalSettingsStore::load(settings_path),
        ui_labels: Mutex::new(cogx_core::contract::UiLabels::default()),
        cache_root,
        startup_show_control: AtomicBool::new(true),
        limits: Default::default(),
        dialogs: Default::default(),
        mount_sources,
        pending_settings_open: Mutex::new(None),
        app_handle: None,
    })
}

// 测试环境用日志根目录拼出设置文件路径，避免写到真实用户目录。
fn registry_path_parent(log_root: &std::path::Path) -> PathBuf {
    log_root.join("settings.json")
}
