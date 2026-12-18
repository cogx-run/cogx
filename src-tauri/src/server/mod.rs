pub mod assets;
pub mod auth;
pub mod csp;
mod dispatch;
pub mod inject;
pub mod route;
pub mod upload;
pub mod ws;

use std::collections::HashMap;
use std::collections::HashSet;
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
use axum::routing::post;
use axum::routing::put;
use cogx_core::CogxError;
use cogx_core::TokenTable;
use cogx_core::WorkspaceRegistry;
use cogx_core::bus::EventBus;
use cogx_core::contract::EventName;
use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PushFrame;
use cogx_core::identity::InstanceTable;
use cogx_core::identity::TokenIdentity;
use cogx_core::time::now_unix_ms;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::log::JsonlLogger;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 本地插件 ready 握手超时时间（秒）。
pub const READY_TIMEOUT_SECS: u64 = 5;

/// 启动资源服务所需的配置。
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// 宿主页静态资源根目录。
    pub host_root: PathBuf,
    /// 插件注入脚本 `cogx-http.min.js` 的路径。
    pub inject_script_path: PathBuf,
    /// JSONL 日志根目录。
    pub log_root: PathBuf,
    /// 全局工作区登记表 `workspaces.json` 的路径。
    pub workspace_registry_path: PathBuf,
    /// 导入上传暂存根目录（`~/.cogx_global/cache/import`）。
    pub import_cache_root: PathBuf,
    /// ready 握手超时秒数；为 0 时不启动超时看护。
    pub ready_timeout_secs: u64,
    /// 插件心跳间隔毫秒；为 0 时不启动心跳。
    pub heartbeat_interval_ms: u64,
    /// 心跳超时毫秒；必须大于 0 才会启用检测。
    pub heartbeat_timeout_ms: u64,
    /// 宿主窗口操作请求出口；测试或无窗口环境下为空。
    pub window_requests: Option<UnboundedSender<WindowRequest>>,
}

/// 正在运行的服务句柄；丢弃句柄不会中止后台服务任务。
pub struct ServerHandle {
    /// 本地服务实际监听端口。
    pub port: u16,
    /// 服务端共享状态；窗口层与托盘需要访问实例表与工作区列表。
    pub state: Arc<ServerState>,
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
    let registry = WorkspaceRegistry::load(config.workspace_registry_path.clone());
    let registry_warning = registry.load_warning().map(|value| value.to_string());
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
        workspace_registry: Mutex::new(registry),
        workspaces: RwLock::new(HashMap::new()),
        host_connections: Mutex::new(HashSet::new()),
        window_requests: Mutex::new(config.window_requests),
        ready_timeout_secs: config.ready_timeout_secs,
        host_root: config.host_root.clone(),
        inject_script,
        import_root: config.import_cache_root.clone(),
        upload_meta_lock: Mutex::new(()),
        logger: JsonlLogger::new(config.log_root.clone()),
        next_connection_id: AtomicU64::new(0),
    });
    // 启动扫描只标记被退出打断的上传会话并记日志，不删除任何缓存文件。
    upload::log_stale_sessions(&state);
    if let Some(warning) = registry_warning {
        state.logger.log_system(
            "warn",
            None,
            None,
            "workspace.registry",
            "LOAD_WARNING",
            Some(warning.as_str()),
        );
    }
    // 启动时只打开勾选了“随工作区启动”的记录；单个工作区失败只记日志，不拖垮服务。
    for workspace_id in state.startup_workspace_ids() {
        if let Err(error) = state.open_workspace(&workspace_id) {
            state.logger.log_system(
                "error",
                Some(&workspace_id),
                None,
                "workspace.open",
                "INTERNAL",
                Some(error.to_string().as_str()),
            );
        }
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
        .route("/__cogxapi/import/upload", post(upload::upload_single))
        .route("/__cogxapi/import/begin", post(upload::begin_directory))
        .route("/__cogxapi/import/file", put(upload::put_directory_file))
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
        state,
        faults: Some(fault_receiver),
        _accept_task: accept_task,
        _heartbeat_task: heartbeat_task,
    })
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
    use cogx_core::contract::WorkspaceRecord;
    use cogx_core::file::write_atomic;
    use std::fs;

    // 覆盖：注入脚本缺失时服务启动直接失败，不降级运行。
    #[tokio::test]
    async fn start_fails_when_inject_script_missing() -> anyhow::Result<()> {
        let root = create_temp_root("server-missing-inject")?;
        let config = ServerConfig {
            host_root: root.join("host"),
            inject_script_path: root.join("missing.js"),
            log_root: root.join("logs"),
            workspace_registry_path: root.join("workspaces.json"),
            import_cache_root: root.join("cache").join("import"),
            ready_timeout_secs: 5,
            heartbeat_interval_ms: 0,
            heartbeat_timeout_ms: 0,
            window_requests: None,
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

    // 覆盖：随启动打开的工作区初始化失败时只记日志，服务继续运行。
    #[tokio::test]
    async fn start_logs_bad_workspace_and_keeps_service_running() -> anyhow::Result<()> {
        let root = create_temp_root("server-bad-workspace")?;
        let inject_path = root.join("inject.js");
        fs::write(&inject_path, "console.info('inject');")?;
        let workspace = root.join("workspace");
        let cogx_dir = workspace.join(".cogx");
        fs::create_dir_all(&cogx_dir)?;
        fs::write(cogx_dir.join("plugins"), "not a directory")?;
        let registry_path = root.join("workspaces.json");
        let records = vec![WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "bad".to_string(),
            path: workspace.to_string_lossy().to_string(),
            last_opened_at: None,
            open_on_startup: true,
        }];
        write_atomic(&registry_path, &serde_json::to_vec_pretty(&records)?)?;
        let config = ServerConfig {
            host_root: root.join("host"),
            inject_script_path: inject_path,
            log_root: root.join("logs"),
            workspace_registry_path: registry_path,
            import_cache_root: root.join("cache").join("import"),
            ready_timeout_secs: 5,
            heartbeat_interval_ms: 0,
            heartbeat_timeout_ms: 0,
            window_requests: None,
        };
        let handle = start(config).await?;
        assert!(handle.port > 0);
        let mut found = false;
        for entry in fs::read_dir(root.join("logs"))? {
            let entry = entry?;
            if entry.path().extension().and_then(|value| value.to_str()) != Some("jsonl") {
                continue;
            }
            let text = fs::read_to_string(entry.path())?;
            if text.contains("workspace.open") && text.contains("INTERNAL") {
                found = true;
            }
        }
        assert!(found);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
