pub mod assets;
pub mod auth;
pub mod csp;
mod dispatch;
pub mod inject;
pub mod route;
pub mod ws;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

use anyhow::Context;
use axum::Router;
use axum::middleware;
use axum::routing::get;
use cogx_core::CogxError;
use cogx_core::Token;
use cogx_core::TokenTable;
use cogx_core::bus::EventBus;
use cogx_core::contract::EventName;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PushFrame;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::InstanceTable;
use cogx_core::identity::TokenIdentity;
use cogx_core::plugin::scan_plugins;
use cogx_core::storage::StorageService;
use cogx_core::time::elapsed_ms_since;
use cogx_core::time::now_unix_ms;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::unbounded_channel;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::log::JsonlLogger;
use crate::state::ServerState;

/// 本地插件 ready 握手超时时间（秒）。
pub const READY_TIMEOUT_SECS: u64 = 5;

/// 启动资源服务所需的配置。
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// 当前服务所属工作区短 ID，用于插件域与引导数据。
    pub workspace_id: WorkspaceId,
    /// 工作区根目录；插件目录与数据目录都由它派生的 `.cogx/` 路径定位。
    pub workspace_root: PathBuf,
    /// 宿主页静态资源根目录。
    pub host_root: PathBuf,
    /// 插件注入脚本 `cogx-http.min.js` 的路径。
    pub inject_script_path: PathBuf,
    /// JSONL 日志根目录。
    pub log_root: PathBuf,
    /// ready 握手超时秒数；为 0 时不启动超时看护。
    pub ready_timeout_secs: u64,
    /// 插件心跳间隔毫秒；为 0 时不启动心跳。
    pub heartbeat_interval_ms: u64,
    /// 心跳超时毫秒；必须大于 0 才会启用检测。
    pub heartbeat_timeout_ms: u64,
}

/// 正在运行的服务句柄；丢弃句柄不会中止后台服务任务。
pub struct ServerHandle {
    /// 本地服务实际监听端口。
    pub port: u16,
    /// 启动时登记的插件入口地址列表。
    pub plugin_urls: Vec<String>,
    /// 插件故障通知出口；窗口层通过 `take_faults` 取走并消费。
    pub faults: Option<UnboundedReceiver<PluginFault>>,
    /// HTTP 服务接收循环任务句柄，随句柄释放。
    _accept_task: JoinHandle<()>,
    /// 心跳调度任务句柄；未启用心跳时为空。
    _heartbeat_task: Option<JoinHandle<()>>,
}

impl ServerHandle {
    /// 取走故障通知接收端；只能取一次。
    pub fn take_faults(&mut self) -> Option<UnboundedReceiver<PluginFault>> {
        self.faults.take()
    }
}

/// 绑定 `127.0.0.1:0` 并启动本地资源服务；绑不上直接报错，不降级。
pub async fn start(config: ServerConfig) -> anyhow::Result<ServerHandle> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .context("failed to bind local server on 127.0.0.1:0")?;
    let address = listener
        .local_addr()
        .context("failed to read local server address")?;
    let port = address.port();
    let inject_script = match std::fs::read_to_string(&config.inject_script_path) {
        Ok(value) => value,
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to read inject script {}: {error}",
                config.inject_script_path.display()
            ))
            .into());
        }
    };

    let mut token_table = TokenTable::new();
    let host_token = token_table.issue(TokenIdentity::host())?;
    let (fault_sender, fault_receiver) = unbounded_channel::<PluginFault>();
    let state = Arc::new(ServerState {
        port,
        host_token,
        tokens: Mutex::new(token_table),
        instances: Mutex::new(InstanceTable::new()),
        connections: Mutex::new(HashMap::new()),
        bus: Mutex::new(EventBus::new()),
        liveness: Mutex::new(cogx_core::liveness::HeartbeatTracker::new()),
        fault_sender: Mutex::new(Some(fault_sender)),
        plugin_assets: RwLock::new(HashMap::new()),
        storage: StorageService::new(config.workspace_root.join(".cogx").join("storage")),
        host_root: config.host_root.clone(),
        inject_script,
        logger: JsonlLogger::new(config.log_root.clone()),
        next_connection_id: AtomicU64::new(0),
    });

    // 窗口层接入前：临时按扫描结果登记实例。
    let plugins_root = config.workspace_root.join(".cogx").join("plugins");
    let scanned = scan_plugins(&plugins_root)?;
    let window_label = format!("workspace-{}", config.workspace_id.as_str());
    let mut plugin_urls: Vec<String> = Vec::new();
    for plugin in scanned {
        let registered = state.register_local_instance(
            &config.workspace_id,
            &plugin.plugin_name,
            PluginMode::Dock,
            window_label.clone(),
        )?;
        let plugin_id = PluginId::from_parts(&SourceId::local(), &plugin.plugin_name);
        state.storage.initialize_usage(&plugin_id)?;
        {
            let mut assets = match state.plugin_assets.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assets.insert(
                registered.domain.clone(),
                crate::state::PluginAsset {
                    directory: plugin.directory.clone(),
                    meta: plugin.meta.clone(),
                },
            );
        }
        if config.ready_timeout_secs > 0 {
            spawn_ready_timeout(
                state.clone(),
                registered.domain.clone(),
                registered.token.clone(),
                config.ready_timeout_secs,
            );
        }
        plugin_urls.push(format!("http://{}:{}/", registered.domain, port));
    }
    let heartbeat_task = if config.heartbeat_interval_ms > 0 && config.heartbeat_timeout_ms > 0 {
        Some(spawn_heartbeat(
            Arc::clone(&state),
            config.heartbeat_interval_ms,
            config.heartbeat_timeout_ms,
        ))
    } else {
        None
    };

    let app = Router::new()
        .route("/__cogxapi/ws", get(ws::handler))
        .fallback(route::fallback)
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::host_guard,
        ));
    let fatal_state = Arc::clone(&state);
    let accept_task = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            let message = error.to_string();
            fatal_state.logger.log_system(
                "error",
                None,
                None,
                "server",
                "stopped",
                Some(message.as_str()),
            );
            eprintln!("[cogx] local server stopped: {message}");
            // 服务是唯一对外入口，无法恢复时结束进程，不留下 GUI 空壳。
            std::process::exit(1);
        }
    });

    Ok(ServerHandle {
        port,
        plugin_urls,
        faults: Some(fault_receiver),
        _accept_task: accept_task,
        _heartbeat_task: heartbeat_task,
    })
}

/// 启动阶段看护：超时未完成内部 ready 握手只记录故障并通知窗口层，不自动关闭插件。
fn spawn_ready_timeout(
    state: Arc<ServerState>,
    domain: String,
    expected_token: Token,
    timeout_secs: u64,
) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(timeout_secs)).await;
        let target = {
            let instances = match state.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match instances.lookup_by_domain(&domain) {
                Some(instance)
                    if instance.token == expected_token
                        && instance.state == InstanceState::Loading =>
                {
                    Some((
                        instance.workspace_id.clone(),
                        instance.plugin_id.clone(),
                        instance.started_at,
                    ))
                }
                _ => None,
            }
        };
        let Some((workspace_id, plugin_id, started_at)) = target else {
            return;
        };
        let elapsed = elapsed_ms_since(started_at);
        state.logger.log_startup(
            "error",
            &workspace_id,
            &plugin_id,
            "cogx_api_ready",
            elapsed,
            Some("ready handshake timed out"),
        );
        state.report_fault(
            PluginFaultKind::ReadyTimeout,
            workspace_id,
            plugin_id,
            domain,
            "ready handshake timed out",
        );
    });
}

/// 中心插件心跳调度：只对可见顶层插件连接发内部 ping，超时只报故障不关闭插件。
fn spawn_heartbeat(state: Arc<ServerState>, interval_ms: u64, timeout_ms: u64) -> JoinHandle<()> {
    let tick_ms = (interval_ms.min(timeout_ms) / 2).max(10);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(tick_ms));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let now = now_unix_ms();
            let pings = {
                let mut tracker = match state.liveness.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                tracker.due_pings(now, interval_ms as i64)
            };
            for (connection, seq) in pings {
                let event = match EventName::parse("_cogx_ping") {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let frame = PushFrame {
                    event,
                    sender: None,
                    data: json!({ "seq": seq }),
                };
                let Ok(bytes) = frame.encode_frame(&[]) else {
                    continue;
                };
                state.send_frame(connection, bytes);
            }
            let faults = {
                let mut tracker = match state.liveness.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                tracker.poll_timeouts(now, timeout_ms as i64)
            };
            for connection in faults {
                let target = {
                    let instances = match state.instances.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    instances.lookup_by_connection(connection).map(|instance| {
                        (
                            instance.workspace_id.clone(),
                            instance.plugin_id.clone(),
                            instance.domain(),
                        )
                    })
                };
                if let Some((workspace_id, plugin_id, domain)) = target {
                    state.report_fault(
                        PluginFaultKind::HeartbeatTimeout,
                        workspace_id,
                        plugin_id,
                        domain,
                        "plugin heartbeat timed out",
                    );
                }
            }
        }
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::ServerConfig;
    use super::start;
    use crate::test_support::create_temp_root;
    use cogx_core::contract::WorkspaceId;

    // 覆盖：注入脚本缺失时服务启动直接失败，不降级运行。
    #[tokio::test]
    async fn start_fails_when_inject_script_missing() -> anyhow::Result<()> {
        let root = create_temp_root("server-missing-inject")?;
        let config = ServerConfig {
            workspace_id: WorkspaceId::parse("w-00")?,
            workspace_root: root.join("workspace"),
            host_root: root.join("host"),
            inject_script_path: root.join("missing.js"),
            log_root: root.join("logs"),
            ready_timeout_secs: 5,
            heartbeat_interval_ms: 0,
            heartbeat_timeout_ms: 0,
        };
        let result = start(config).await;
        match result {
            Ok(_) => return Err(anyhow::anyhow!("start should fail without inject script")),
            Err(error) => {
                assert!(error.to_string().contains("inject script"));
            }
        }
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：插件根目录被普通文件占用时启动失败。
    #[tokio::test]
    async fn start_fails_when_plugins_root_is_file() -> anyhow::Result<()> {
        let root = create_temp_root("server-bad-plugins-root")?;
        let inject_path = root.join("inject.js");
        std::fs::write(&inject_path, "console.info('inject');")?;
        let workspace = root.join("workspace");
        let cogx_dir = workspace.join(".cogx");
        std::fs::create_dir_all(&cogx_dir)?;
        std::fs::write(cogx_dir.join("plugins"), "not a directory")?;
        let config = ServerConfig {
            workspace_id: WorkspaceId::parse("w-00")?,
            workspace_root: workspace,
            host_root: root.join("host"),
            inject_script_path: inject_path,
            log_root: root.join("logs"),
            ready_timeout_secs: 5,
            heartbeat_interval_ms: 0,
            heartbeat_timeout_ms: 0,
        };
        let result = start(config).await;
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
