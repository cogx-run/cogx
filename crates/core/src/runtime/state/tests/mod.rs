// 状态模块单元测试入口：共享测试夹具与按领域拆分的用例子模块。

use super::CoreRuntime;
use super::CoreRuntimeConfig;
use super::HostConnection;
use super::JsonlLogger;
use crate::GlobalSettingsStore;
use crate::MountSourceRegistry;
use crate::TokenTable;
use crate::WorkspaceRegistry;
use crate::contract::EventName;
use crate::contract::HOST_SENDER;
use crate::contract::PluginId;
use crate::contract::PushFrame;
use crate::contract::WorkspaceId;
use crate::identity::TokenIdentity;
use crate::runtime::ports::EventSink;
use crate::runtime::ports::NoopMetricsPort;
use crate::runtime::ports::NoopWindowPort;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

mod connections;
mod language;
mod limits;
mod runtime;
mod theme_schedule;
mod tokens;

// 组装最小 CoreRuntime，避免单测启动真实网络与运行时；预签发控制中心窗口令牌。
pub(crate) fn create_state(log_root: PathBuf) -> anyhow::Result<CoreRuntime> {
    let mut token_table = TokenTable::new();
    token_table.issue(TokenIdentity::control("control".to_string()))?;
    let registry_path = log_root.join("workspaces.json");
    let settings_path = registry_path_parent(&log_root);
    let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
    Ok(CoreRuntime::new(CoreRuntimeConfig {
        tokens: token_table,
        connections: Default::default(),
        state_sync_interval_ms: 0,
        fault_sender: None,
        workspace: crate::runtime::state::WorkspaceService::new(WorkspaceRegistry::load(
            registry_path,
        )),
        plugin_resources: Default::default(),
        ready_timeout_secs: 0,
        built_in_root: PathBuf::new(),
        logger: JsonlLogger::new(log_root),
        timers: None,
        clock: Arc::new(crate::runtime::ports::FallbackClockPort),
        settings: GlobalSettingsStore::load(settings_path),
        ui_labels: crate::contract::UiLabels::default(),
        startup_show_control: true,
        limits: Default::default(),
        dialogs: Default::default(),
        mount_sources,
        pending_settings_open: None,
        window_port: Arc::new(NoopWindowPort),
        metrics_port: Arc::new(NoopMetricsPort),
        event_sink: Arc::new(TestEventSink),
    }))
}

// 测试环境用日志根目录拼出设置文件路径，避免写到真实用户目录。
fn registry_path_parent(log_root: &std::path::Path) -> PathBuf {
    log_root.join("settings.json")
}

// 测试事件端口：按与 Web 服务层相同的帧格式投递到测试连接通道。
struct TestEventSink;

impl TestEventSink {
    // 编码一条宿主推送帧。
    fn encode(event: &str, data: Value) -> Option<Vec<u8>> {
        let event_name = EventName::parse(event).ok()?;
        let frame = PushFrame {
            event: event_name,
            sender: HOST_SENDER.to_string(),
            data,
            binary: false,
        };
        frame.encode_frame(&[]).ok()
    }
}

impl EventSink for TestEventSink {
    fn broadcast_host_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let Some(bytes) = Self::encode(event, data.clone()) else {
            return;
        };
        let connections: Vec<HostConnection> = core.connections().host_connections_snapshot();
        for connection in connections {
            if !connection.accepts_event(&data) {
                continue;
            }
            core.send_frame(connection.connection_id, bytes.clone());
        }
    }

    fn push_plugin_event_to_instance(
        &self,
        core: &CoreRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        event: &str,
        data: Value,
    ) {
        let Some(bytes) = Self::encode(event, data) else {
            return;
        };
        let connections = {
            let tokens = core
                .tokens()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match tokens.find_plugin(workspace_id, plugin_id) {
                Some((_, identity)) => identity.page_connections().to_vec(),
                None => return,
            }
        };
        for connection in connections {
            core.send_frame(connection, bytes.clone());
        }
    }

    fn broadcast_plugin_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let Some(bytes) = Self::encode(event, data) else {
            return;
        };
        let connections = {
            let tokens = core
                .tokens()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut list = Vec::new();
            for entry in tokens.plugin_instances() {
                list.extend(entry.page_connections().iter().copied());
            }
            list
        };
        for connection in connections {
            core.send_frame(connection, bytes.clone());
        }
    }

    fn push_injection_change(
        &self,
        _core: &CoreRuntime,
        _workspace_id: &WorkspaceId,
        _plugin_id: &PluginId,
        _enabled: bool,
    ) {
    }
}
