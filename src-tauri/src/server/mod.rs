pub mod assets;
pub mod auth;
pub mod csp;
pub mod inject;
pub mod route;
pub mod ws;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::time::Duration;

use anyhow::Context;
use axum::middleware;
use axum::routing::get;
use axum::Router;
use cogx_core::bus::EventBus;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::InstanceTable;
use cogx_core::identity::TokenIdentity;
use cogx_core::plugin::scan_plugins;
use cogx_core::CogxError;
use cogx_core::TokenTable;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::log::JsonlLogger;
use crate::state::elapsed_ms_since;
use crate::state::ServerState;

/// 本地插件 ready 握手超时时间（秒）。
pub const READY_TIMEOUT_SECS: u64 = 5;

/// 启动资源服务所需的配置。
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub workspace_id: WorkspaceId,
    pub plugins_root: PathBuf,
    pub host_root: PathBuf,
    pub inject_script_path: PathBuf,
    pub log_root: PathBuf,
    /// ready 握手超时秒数；为 0 时不启动超时看护。
    pub ready_timeout_secs: u64,
}

/// 正在运行的服务句柄；丢弃句柄不会中止后台服务任务。
pub struct ServerHandle {
    pub port: u16,
    pub plugin_urls: Vec<String>,
    _accept_task: JoinHandle<()>,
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
            return Err(CogxError::new(
                ErrorCode::Internal,
                format!(
                    "failed to read inject script {}: {error}",
                    config.inject_script_path.display()
                ),
            )
            .into());
        }
    };

    let mut token_table = TokenTable::new();
    let host_token = token_table.issue(TokenIdentity::host())?;
    let state = Arc::new(ServerState {
        port,
        host_token,
        tokens: Mutex::new(token_table),
        instances: Mutex::new(InstanceTable::new()),
        connections: Mutex::new(HashMap::new()),
        bus: Mutex::new(EventBus::new()),
        plugin_dirs: RwLock::new(HashMap::new()),
        host_root: config.host_root.clone(),
        inject_script,
        logger: JsonlLogger::new(config.log_root.clone()),
        next_connection_id: AtomicU64::new(0),
    });

    // 批次 1：临时按扫描结果登记实例，完整工作区登记在批次 2。
    let scanned = scan_plugins(&config.plugins_root)?;
    let window_label = format!("workspace-{}", config.workspace_id.as_str());
    let mut plugin_urls: Vec<String> = Vec::new();
    for plugin in scanned {
        let registered = state.register_local_instance(
            &config.workspace_id,
            &plugin.plugin_name,
            PluginMode::Dock,
            window_label.clone(),
        )?;
        {
            let mut dirs = match state.plugin_dirs.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            dirs.insert(registered.domain.clone(), plugin.directory);
        }
        let plugin_id = PluginId::from_parts(&SourceId::local(), &plugin.plugin_name);
        if config.ready_timeout_secs > 0 {
            spawn_ready_timeout(
                state.clone(),
                registered.domain.clone(),
                config.workspace_id.clone(),
                plugin_id,
                registered.started_at,
                config.ready_timeout_secs,
            );
        }
        plugin_urls.push(format!("http://{}:{}/", registered.domain, port));
    }

    let app = Router::new()
        .route("/__cogxapi/ws", get(ws::handler))
        .fallback(route::fallback)
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::host_guard,
        ));
    let accept_task = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            // 服务崩溃时先记录；窗口重载与看护在后续批次补齐。
            eprintln!("[cogx] local server stopped: {error}");
        }
    });

    Ok(ServerHandle {
        port,
        plugin_urls,
        _accept_task: accept_task,
    })
}

/// 启动阶段看护：超时仍未完成内部 ready 握手就结束实例、移除令牌并记日志。
fn spawn_ready_timeout(
    state: Arc<ServerState>,
    domain: String,
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
    started_at: i64,
    timeout_secs: u64,
) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(timeout_secs)).await;
        let expired = {
            let mut instances = match state.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let still_loading = match instances.lookup_by_domain(&domain) {
                Some(instance) => instance.state == InstanceState::Loading,
                None => false,
            };
            if still_loading {
                instances.remove_by_domain(&domain);
                true
            } else {
                false
            }
        };
        if !expired {
            return;
        }
        {
            let mut tokens = match state.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.revoke_instance(&workspace_id, &plugin_id);
        }
        {
            let mut dirs = match state.plugin_dirs.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            dirs.remove(&domain);
        }
        let elapsed = elapsed_ms_since(started_at);
        state.logger.log_startup(
            "error",
            &workspace_id,
            &plugin_id,
            "cogx_api_ready",
            elapsed,
            Some("ready handshake timed out"),
        );
        // 弹窗提示依赖窗口层，批次 1 先写日志并输出终端。
        eprintln!("[cogx] plugin ready handshake timed out: {plugin_id}");
    });
}

#[cfg(test)]
mod tests {
    use super::start;
    use super::ServerConfig;
    use cogx_core::contract::WorkspaceId;
    use std::path::PathBuf;
    use std::time::SystemTime;
    use std::time::UNIX_EPOCH;

    fn create_temp_root(tag: &str) -> anyhow::Result<PathBuf> {
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let root = std::env::temp_dir().join(format!(
            "cogx-server-mod-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root)?;
        Ok(root)
    }

    #[tokio::test]
    async fn start_fails_when_inject_script_missing() -> anyhow::Result<()> {
        let root = create_temp_root("missing-inject")?;
        let config = ServerConfig {
            workspace_id: WorkspaceId::parse("w-00")?,
            plugins_root: root.join("plugins"),
            host_root: root.join("host"),
            inject_script_path: root.join("missing.js"),
            log_root: root.join("logs"),
            ready_timeout_secs: 5,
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

    #[tokio::test]
    async fn start_fails_when_plugins_root_is_file() -> anyhow::Result<()> {
        let root = create_temp_root("bad-plugins-root")?;
        let inject_path = root.join("inject.js");
        std::fs::write(&inject_path, "console.info('inject');")?;
        let plugins_file = root.join("plugins");
        std::fs::write(&plugins_file, "not a directory")?;
        let config = ServerConfig {
            workspace_id: WorkspaceId::parse("w-00")?,
            plugins_root: plugins_file,
            host_root: root.join("host"),
            inject_script_path: inject_path,
            log_root: root.join("logs"),
            ready_timeout_secs: 5,
        };
        let result = start(config).await;
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
