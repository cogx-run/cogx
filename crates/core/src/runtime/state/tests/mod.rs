// 状态模块单元测试入口：共享测试夹具与按领域拆分的用例子模块。

use super::CoreRuntime;
use super::JsonlLogger;
use crate::GlobalSettingsStore;
use crate::MountSourceRegistry;
use crate::TokenTable;
use crate::WorkspaceRegistry;
use crate::identity::TokenIdentity;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

mod connections;
mod language;
mod limits;
mod runtime;
mod tokens;

// 组装最小 CoreRuntime，避免单测启动真实网络与运行时；预签发控制中心窗口令牌。
fn create_state(log_root: PathBuf) -> anyhow::Result<CoreRuntime> {
    let mut token_table = TokenTable::new();
    token_table.issue(TokenIdentity::control("control".to_string()))?;
    let registry_path = log_root.join("workspaces.json");
    let settings_path = registry_path_parent(&log_root);
    let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
    Ok(CoreRuntime {
        tokens: Mutex::new(token_table),
        connections: Default::default(),
        state_sync_interval_ms: 0,
        fault_sender: Mutex::new(None),
        workspace: crate::runtime::state::WorkspaceService::new(WorkspaceRegistry::load(
            registry_path,
        )),
        plugin_resources: Default::default(),
        window_requests: Mutex::new(None),
        ready_timeout_secs: 0,
        built_in_root: PathBuf::new(),
        logger: JsonlLogger::new(log_root),
        timers: None,
        settings: GlobalSettingsStore::load(settings_path),
        ui_labels: Mutex::new(crate::contract::UiLabels::default()),
        startup_show_control: AtomicBool::new(true),
        limits: Default::default(),
        dialogs: Default::default(),
        mount_sources,
        pending_settings_open: Mutex::new(None),
        window_port: Arc::new(crate::runtime::ports::NoopWindowPort),
    })
}

// 测试环境用日志根目录拼出设置文件路径，避免写到真实用户目录。
fn registry_path_parent(log_root: &std::path::Path) -> PathBuf {
    log_root.join("settings.json")
}
