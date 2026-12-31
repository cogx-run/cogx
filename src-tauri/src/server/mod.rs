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
use cogx_core::contract::IMPORT_BEGIN_PATH;
use cogx_core::contract::IMPORT_FILE_PATH;
use cogx_core::contract::IMPORT_UPLOAD_PATH;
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
    /// 插件类型声明 `plugin-api/cogx.d.ts` 的路径（随包资源目录下，由启动解压到 `~/.cogx_global/assets/`）。
    pub types_path: PathBuf,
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
    let (launcher_store, launcher_warning) = cogx_core::launcher::LauncherStore::load(
        config.launchers_path.clone(),
        config.cache_root.join("launchers"),
    );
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
        launchers: launcher_store,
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
        types_path: config.types_path.clone(),
        app_handle: config.app_handle,
        startup_notice: Mutex::new(ui_error),
        invalid_frame_logs: Mutex::new(crate::server::frame_log::InvalidFrameLimiter::new()),
        control_theme_context,
        shortcut_conflicts: Mutex::new(Vec::new()),
    });
    let timer_task = tasks::spawn_timer_dispatcher(Arc::clone(&state), timer_receiver);
    let reload_task = crate::reload::spawn_auto_reload_watcher(Arc::clone(&state));
    // 启动扫描只标记被退出打断的上传会话并记日志，不删除任何缓存文件。
    upload::log_stale_sessions(&state);
    let shortcut_warning = state
        .core
        .call_blocking(|core| core.shortcut_load_warning())
        .ok()
        .flatten();
    for (event, warning) in [
        ("workspace.registry", registry_warning),
        ("settings", settings_warning),
        ("source.mount", mount_warning),
        ("launcher.store", launcher_warning),
        ("shortcut", shortcut_warning),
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
        .route(IMPORT_UPLOAD_PATH, post(upload::upload_single))
        .route(IMPORT_BEGIN_PATH, post(upload::begin_directory))
        .route(IMPORT_FILE_PATH, put(upload::put_directory_file))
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
mod tests;
