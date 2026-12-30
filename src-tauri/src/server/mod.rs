pub mod assets;
pub mod auth;
pub(crate) mod dispatch;
pub mod events;
pub(crate) mod frame_log;
pub mod injection;
pub(crate) mod push;
pub mod route;
mod tasks;
pub(crate) mod theme;
pub mod upload;
pub mod ws;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use anyhow::Context;
use axum::Router;
use axum::middleware;
use axum::routing::get;
use axum::routing::post;
use axum::routing::put;
use cogx_core::CogxError;
use cogx_core::GlobalSettingsStore;
use cogx_core::MountSourceRegistry;
use cogx_core::TokenTable;
use cogx_core::WorkspaceRegistry;
use cogx_core::contract::PluginFault;
use cogx_core::identity::TokenIdentity;
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;
use tokio::task::JoinHandle;

use crate::state::{CoreHandle, CoreRuntime, CoreRuntimeConfig, ServerState, WorkspaceService};
use crate::window::WindowRequest;
use cogx_core::logs::JsonlLogger;
use cogx_core::runtime::timer::TimerService;

/// 启动资源服务所需的配置。
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// 宿主页静态资源根目录。
    pub host_root: PathBuf,
    /// CogX 基础样式 `themes/cogx-base.css` 的路径（随包资源根目录下）。
    pub base_style_path: PathBuf,
    /// 随客户端打包的只读内置插件源码根目录（`assets/plugins`）。
    pub built_in_root: PathBuf,
    /// 插件注入脚本 `plugin-api-http.min.js` 的路径。
    pub inject_script_path: PathBuf,
    /// Weblet IPC 注入脚本 `plugin-api-ipc.min.js` 的路径。
    pub ipc_inject_script_path: PathBuf,
    /// JSONL 日志根目录。
    pub log_root: PathBuf,
    /// 全局工作区登记表 `workspaces.json` 的路径。
    pub workspace_registry_path: PathBuf,
    /// 导入上传暂存根目录（`~/.cogx_global/cache/import`）。
    pub import_cache_root: PathBuf,
    /// 全局缓存根目录（`~/.cogx_global/cache`），缓存管理清空范围。
    pub cache_root: PathBuf,
    /// 全局设置文件路径（`~/.cogx_global/settings.json`）。
    pub settings_path: PathBuf,
    /// 全局启动器配置路径（`~/.cogx_global/launchers.json`）。
    pub launchers_path: PathBuf,
    /// 启动初始化 settings.json 时为空语言占位的默认语言（系统 locale）。
    pub default_language: cogx_core::contract::UiLanguage,
    /// 全局挂载源登记目录（`~/.cogx_global/sources`）。
    pub sources_root: PathBuf,
    /// 内置 AI 助手文档目录（随包资源 `assets/doc`）。
    pub docs_root: PathBuf,
    /// 页面状态同步间隔毫秒；随 ready 响应下发给插件页面，为 0 表示不要求周期同步。
    pub state_sync_interval_ms: u64,
    /// 页面状态同步超时毫秒；必须大于 0 才会启用超时监测。
    pub state_sync_timeout_ms: u64,
    /// 宿主窗口操作请求出口；测试或无窗口环境下为空。
    pub window_requests: Option<UnboundedSender<WindowRequest>>,
    /// Tauri 应用句柄；用于调用系统原生目录选择等宿主能力，测试环境为空。
    pub app_handle: Option<tauri::AppHandle>,
}

/// 正在运行的服务句柄；丢弃句柄不会中止后台服务任务。
pub struct ServerHandle {
    /// 本地服务实际监听端口。
    pub port: u16,
    /// 服务端共享状态；窗口层与托盘需要访问内存令牌表与工作区列表。
    pub state: Arc<ServerState>,
    /// 插件故障通知出口；窗口层通过 `take_faults` 取走并消费。
    pub faults: Option<UnboundedReceiver<PluginFault>>,
    /// 服务致命失败通知；组合根通过 `take_fatal` 取走后决定进程退出。
    fatal: Option<tokio::sync::oneshot::Receiver<String>>,
    /// HTTP 服务接收循环任务句柄，随句柄释放。
    _accept_task: JoinHandle<()>,
    /// 页面状态同步超时监测任务句柄；未启用时为空。
    _state_sync_task: Option<JoinHandle<()>>,
    /// 定时回回调分发任务句柄。
    _timer_task: JoinHandle<()>,
    /// 自动重载目录轮询任务句柄。
    _reload_task: JoinHandle<()>,
}

impl ServerHandle {
    /// 取走故障通知接收端；只能取一次。
    pub fn take_faults(&mut self) -> Option<UnboundedReceiver<PluginFault>> {
        self.faults.take()
    }

    /// 取走服务致命失败通知接收端；只能取一次。
    pub fn take_fatal(&mut self) -> Option<tokio::sync::oneshot::Receiver<String>> {
        self.fatal.take()
    }
}

// 读取服务启动必需的文本资源；失败包装成内部错误。
fn read_required(path: &std::path::Path, label: &str) -> anyhow::Result<String> {
    cogx_fs::read_to_string(path).map_err(|error| {
        CogxError::internal(format!(
            "failed to read {label} {}: {error}",
            path.display()
        ))
        .into()
    })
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
    let inject_script = read_required(&config.inject_script_path, "inject script")?;
    let ipc_inject_script = read_required(&config.ipc_inject_script_path, "ipc inject script")?;
    let base_style = read_required(&config.base_style_path, "base style")?;

    let mut token_table = TokenTable::new();
    if config.app_handle.is_none() {
        // 无窗口层测试环境预签发控制中心令牌，保证控制中心页面可加载；
        // 真实窗口层下控制中心令牌在窗口创建时签发、窗口销毁时吊销。
        token_table.issue(TokenIdentity::control("control".to_string()))?;
    }
    let (fault_sender, fault_receiver) = unbounded_channel::<PluginFault>();
    let clock = Arc::new(crate::platform::clock::PlatformClockPort);
    let (timer_service, timer_receiver) =
        TimerService::start(Arc::clone(&clock) as Arc<dyn cogx_core::runtime::ports::ClockPort>)?;
    let registry = WorkspaceRegistry::load(config.workspace_registry_path.clone());
    let registry_warning = registry.load_warning().map(|value| value.to_string());
    let settings =
        GlobalSettingsStore::load_or_init(config.settings_path.clone(), config.default_language);
    let settings_warning = settings.load_warning().map(|value| value.to_string());
    let mount_sources = Arc::new(MountSourceRegistry::load(config.sources_root.clone()));
    let mount_warning = mount_sources.load_warning().map(|value| value.to_string());
    let launcher_service = Arc::new(crate::launcher::LauncherService::load(
        config.launchers_path.clone(),
    ));
    let launcher_warning = launcher_service
        .load_warning()
        .map(|value| value.to_string());
    let window_port = Arc::new(crate::window::TauriWindowPort::new(
        config.app_handle.clone(),
        config.window_requests,
    ));
    let control_theme_context = Arc::new(Mutex::new(crate::state::ControlThemeContext::default()));
    let runtime = CoreRuntime::new(CoreRuntimeConfig {
        tokens: token_table,
        connections: Default::default(),
        state_sync_interval_ms: config.state_sync_interval_ms,
        fault_sender: Some(fault_sender),
        workspace: WorkspaceService::new(registry),
        plugin_resources: Default::default(),
        built_in_root: config.built_in_root.clone(),
        logger: JsonlLogger::new(config.log_root.clone()),
        timers: Some(Arc::new(timer_service)),
        clock: Arc::clone(&clock) as Arc<dyn cogx_core::runtime::ports::ClockPort>,
        settings,
        startup_show_control: true,
        limits: Default::default(),
        dialogs: Default::default(),
        mount_sources,
        pending_settings_open: None,
        window_port,
        metrics_port: Arc::new(crate::platform::metrics::PlatformMetricsPort),
        event_sink: Arc::new(crate::server::events::WebEventSink::new(
            port,
            Arc::clone(&control_theme_context),
            base_style.clone(),
        )),
    });
    let core = CoreHandle::spawn(runtime)?;
    // 启动时校验当前 UI：缺失或页面不全时回退内置默认 UI，并记录提示文本供启动流程弹窗。
    let fallback_host_root = config.host_root.clone();
    let (ui_error, host_root) = core
        .call(move |core| {
            let ui_error = core
                .ensure_active_ui_valid()
                .err()
                .map(|error| error.to_string());
            let host_root = core
                .resolve_ui(&core.settings().get().ui)
                .map(|ui| ui.directory)
                .unwrap_or(fallback_host_root);
            (ui_error, host_root)
        })
        .await?;
    let state = Arc::new(ServerState {
        core,
        port,
        host_root: std::sync::RwLock::new(host_root),
        base_style,
        inject_script,
        ipc_inject_script,
        import_root: config.import_cache_root.clone(),
        cache_root: config.cache_root.clone(),
        docs_root: config.docs_root.clone(),
        app_handle: config.app_handle,
        startup_notice: Mutex::new(ui_error),
        invalid_frame_logs: Mutex::new(crate::server::frame_log::InvalidFrameLimiter::new()),
        control_theme_context,
        launchers: launcher_service,
    });
    let timer_task = tasks::spawn_timer_dispatcher(Arc::clone(&state), timer_receiver);
    let reload_task = crate::reload::spawn_auto_reload_watcher(Arc::clone(&state));
    // 启动扫描只标记被退出打断的上传会话并记日志，不删除任何缓存文件。
    upload::log_stale_sessions(&state);
    for (event, warning) in [
        ("workspace.registry", registry_warning),
        ("settings", settings_warning),
        ("source.mount", mount_warning),
        ("launcher.store", launcher_warning),
    ] {
        if let Some(warning) = warning {
            state.logger().log_system(
                "warn",
                None,
                None,
                event,
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
    }
    // 启动偏好：执行启用的随 CogX 启动条目；任一条目失败或没有条目时回退控制中心。
    let startup_plan = state.core.call(|core| core.startup_plan()).await?;
    let has_startup_entries = !startup_plan.entries.is_empty();
    let mut startup_failed = false;
    for entry in startup_plan.entries {
        let workspace_id = entry.workspace_id.clone();
        let result: anyhow::Result<()> = match entry.target {
            None => {
                let id = workspace_id.clone();
                match state
                    .core
                    .call(move |core| core.open_workspace(&workspace_id))
                    .await?
                {
                    Ok(_) => Ok(()),
                    Err(error) => {
                        state.logger().log_system(
                            "error",
                            Some(&id),
                            None,
                            "workspace.open",
                            "INTERNAL",
                            Some(error.to_string().as_str()),
                        );
                        Err(error)
                    }
                }
            }
            Some(target) => match target.kind {
                cogx_core::contract::StartupTargetKind::Plugin => {
                    let plugin_id = match cogx_core::contract::PluginId::parse(&target.target_id) {
                        Ok(id) => id,
                        Err(error) => {
                            startup_failed = true;
                            state.logger().log_system(
                                "error",
                                Some(&workspace_id),
                                None,
                                "plugin.startup",
                                "INVALID_ARGUMENT",
                                Some(error.to_string().as_str()),
                            );
                            continue;
                        }
                    };
                    let id = plugin_id.clone();
                    let target_workspace = workspace_id.clone();
                    let outcome = state
                        .core
                        .call(move |core| {
                            core.open_plugin_internal(
                                &target_workspace,
                                &plugin_id,
                                cogx_core::runtime::workspace::WakeOptions {
                                    focus_when_running: false,
                                    notify_failure: false,
                                    ..Default::default()
                                },
                            )
                        })
                        .await?;
                    match outcome {
                        Ok(_) => Ok(()),
                        Err(error) => {
                            state.logger().log_system(
                                "error",
                                Some(&workspace_id),
                                Some(&id),
                                "plugin.startup",
                                "INTERNAL",
                                Some(error.to_string().as_str()),
                            );
                            Err(error)
                        }
                    }
                }
                cogx_core::contract::StartupTargetKind::Preset => {
                    let preset_id = match cogx_core::contract::PresetId::parse(&target.target_id) {
                        Ok(id) => id,
                        Err(error) => {
                            startup_failed = true;
                            state.logger().log_system(
                                "error",
                                Some(&workspace_id),
                                None,
                                "preset.startup",
                                "INVALID_ARGUMENT",
                                Some(error.to_string().as_str()),
                            );
                            continue;
                        }
                    };
                    let target_workspace = workspace_id.clone();
                    let outcome = state
                        .core
                        .call(move |core| core.open_preset(&target_workspace, &preset_id))
                        .await?;
                    match outcome {
                        Ok(_) => Ok(()),
                        Err(error) => {
                            state.logger().log_system(
                                "error",
                                Some(&workspace_id),
                                None,
                                "preset.startup",
                                "INTERNAL",
                                Some(error.to_string().as_str()),
                            );
                            Err(error)
                        }
                    }
                }
            },
        };
        if result.is_err() {
            startup_failed = true;
        }
    }
    let show_control = startup_plan.open_control_center || startup_failed || !has_startup_entries;
    state
        .core
        .call(move |core| core.set_startup_show_control(show_control))
        .await?;
    // 启动恢复：仅真实窗口层下按当前显示器列表恢复上次运行中的壁纸模式槽位。
    if state.app_handle.is_some() {
        let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
        state
            .core
            .call(move |core| core.restore_wallpapers(&monitors))
            .await?;
    }
    let state_sync_task = if config.state_sync_timeout_ms > 0 {
        Some(tasks::spawn_state_sync_monitor(
            Arc::clone(&state),
            config.state_sync_timeout_ms,
        ))
    } else {
        None
    };

    let app = Router::new()
        .route("/__plugin_api/ws", get(ws::handler))
        .route("/__plugin_api/import/upload", post(upload::upload_single))
        .route("/__plugin_api/import/begin", post(upload::begin_directory))
        .route("/__plugin_api/import/file", put(upload::put_directory_file))
        .fallback(route::fallback)
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::host_guard,
        ));
    let fatal_state = Arc::clone(&state);
    let (fatal_sender, fatal_receiver) = tokio::sync::oneshot::channel();
    let accept_task = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            let message = error.to_string();
            fatal_state.logger().log_system(
                "error",
                None,
                None,
                "server",
                "stopped",
                Some(message.as_str()),
            );
            eprintln!("[cogx] local server stopped: {message}");
            // 服务是唯一对外入口，无法恢复时把失败交给组合根决定进程退出，不在服务层直接退进程。
            let _ = fatal_sender.send(message);
        }
    });

    Ok(ServerHandle {
        port,
        state,
        faults: Some(fault_receiver),
        fatal: Some(fatal_receiver),
        _accept_task: accept_task,
        _state_sync_task: state_sync_task,
        _timer_task: timer_task,
        _reload_task: reload_task,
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
            base_style_path: root.join("themes").join("cogx-base.css"),
            built_in_root: root.join("assets").join("plugins"),
            inject_script_path: root.join("missing.js"),
            ipc_inject_script_path: root.join("missing-ipc.js"),
            log_root: root.join("logs"),
            workspace_registry_path: root.join("workspaces.json"),
            import_cache_root: root.join("cache").join("import"),
            cache_root: root.join("cache"),
            settings_path: root.join("settings.json"),
            launchers_path: root.join("launchers.json"),
            default_language: cogx_core::contract::UiLanguage::ZhCn,
            sources_root: root.join("sources"),
            docs_root: root.join("assets").join("doc"),
            state_sync_interval_ms: 0,
            state_sync_timeout_ms: 0,
            window_requests: None,
            app_handle: None,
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
        let ipc_inject_path = root.join("inject-ipc.js");
        fs::write(&ipc_inject_path, "console.info('ipc');")?;
        fs::create_dir_all(root.join("themes"))?;
        fs::write(
            root.join("themes").join("cogx-base.css"),
            ":root{--background:#ffffff}",
        )?;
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
        }];
        write_atomic(&registry_path, &serde_json::to_vec_pretty(&records)?)?;
        // 通过启动偏好条目显式打开损坏工作区，验证启动失败只记日志且服务继续运行。
        fs::write(
            root.join("settings.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "startup": {
                    "open_control_center": false,
                    "entries": [
                        { "enabled": true, "workspace_id": "w-00", "target": null }
                    ]
                }
            }))?,
        )?;
        let config = ServerConfig {
            host_root: root.join("host"),
            base_style_path: root.join("themes").join("cogx-base.css"),
            built_in_root: root.join("assets").join("plugins"),
            inject_script_path: inject_path,
            ipc_inject_script_path: ipc_inject_path,
            log_root: root.join("logs"),
            workspace_registry_path: registry_path,
            import_cache_root: root.join("cache").join("import"),
            cache_root: root.join("cache"),
            settings_path: root.join("settings.json"),
            launchers_path: root.join("launchers.json"),
            default_language: cogx_core::contract::UiLanguage::ZhCn,
            sources_root: root.join("sources"),
            docs_root: root.join("assets").join("doc"),
            state_sync_interval_ms: 0,
            state_sync_timeout_ms: 0,
            window_requests: None,
            app_handle: None,
        };
        let handle = start(config).await?;
        assert!(handle.port > 0);
        // 日志由写线程异步落盘，读取前先刷出队列避免竞态。
        handle.state.flush_logs();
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
