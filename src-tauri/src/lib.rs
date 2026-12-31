mod assets;
pub mod host;
mod i18n;
pub mod ipc;
pub mod platform;
pub mod reload;
pub mod server;
pub mod shortcut;
pub mod state;
pub mod tray;
pub mod window;

use std::path::PathBuf;
use std::sync::Arc;

use server::ServerConfig;
use server::ServerHandle;
use tauri::Manager;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::unbounded_channel;

/// 宿主后台服务句柄：随 Tauri 应用生命周期存活，退出时一并释放。
struct BackgroundServices {
    /// 常驻多线程运行时，承载本地 HTTP/WS 服务与后台任务。
    _runtime: tokio::runtime::Runtime,
    /// 本地资源服务句柄，持有端口、监听任务与心跳任务。
    _server: ServerHandle,
}

/// 启动 Tauri 应用：初始化单实例、本地资源服务、窗口、托盘与后台调度。
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 应用单实例是硬要求：单实例插件必须最先注册。
    // 第二个进程在插件初始化阶段就把参数转交给已运行实例并退出，不会进入 setup，
    // 因此在任何磁盘写入之前结束，不碰工作区文件、配置或日志。
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, args, cwd| {
            // 单实例回调接收第二个进程转交的参数；CLI / DeepLink 动作解析留待后续生态批次。
            println!("[cogx] second instance forwarded arguments: {args:?} (cwd: {cwd})");
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    shortcut::handle_global_shortcut(app, shortcut, event);
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![ipc::cogx_ipc, ipc::cogx_ipc_open])
        .setup(|app| {
            // 启动早期界面语言：优先 settings.json 已保存语言，否则按系统 locale 兜底。
            let default_language = startup_language();
            // 平台准入检测在启动本地服务与创建窗口之前执行；不达标用系统原生提示后退出。
            if let Err(message) = platform::prompt::check_platform_baseline(default_language) {
                eprintln!("[cogx] platform baseline check failed: {message}");
                let _ =
                    platform::prompt::show_native_alert(app.handle(), "CogX", &message, "error");
                app.handle().exit(0);
                return Ok(());
            }
            // 单实例检查通过后才启动运行时与本地服务；服务起不来直接停，不降级。
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(value) => value,
                Err(error) => {
                    let detail = error.to_string();
                    let message = crate::i18n::text_with(
                        default_language,
                        "startup.runtimeFailed",
                        &[("detail", detail.as_str())],
                    );
                    abort_startup(app.handle(), message.as_str());
                    return Ok(());
                }
            };
            let (window_sender, window_receiver) = unbounded_channel();
            let mut server = match start_local_server(
                &runtime,
                app.handle(),
                Some(window_sender),
                default_language,
            ) {
                Ok(value) => value,
                Err(error) => {
                    // 本地服务启动失败：日志器尚未创建，错误写到 stderr 并弹系统原生提示后退出。
                    let detail = error.to_string();
                    let message = crate::i18n::text_with(
                        default_language,
                        "startup.serverFailed",
                        &[("detail", detail.as_str())],
                    );
                    abort_startup(app.handle(), message.as_str());
                    return Ok(());
                }
            };
            let port = server.port;
            println!("CogX local server: http://cogx.localhost:{port}/");
            // 服务是唯一对外入口，致命失败后由组合根结束进程，不留下 GUI 空壳。
            if let Some(fatal) = server.take_fatal() {
                let fatal_app = app.handle().clone();
                runtime.spawn(async move {
                    if fatal.await.is_ok() {
                        fatal_app.exit(1);
                    }
                });
            }
            if let Some(notice) = server.state.take_startup_notice() {
                let message = crate::i18n::text_with(
                    default_language,
                    "startup.uiFallback",
                    &[("detail", notice.as_str())],
                );
                let _ = platform::prompt::show_native_alert(
                    app.handle(),
                    "CogX",
                    message.as_str(),
                    "error",
                );
            }
            // 窗口上下文同时服务窗口请求、Solo 窗口事件与托盘动作。
            app.manage(window::WindowContext::new(port, Arc::clone(&server.state)));
            app.manage(ipc::IpcRuntime::default());
            // 是否显示控制中心由启动偏好决定；要打开的工作区主窗已由服务端排入窗口请求队列。
            let open_control = server
                .state
                .core
                .call_blocking(|core| core.should_open_startup_control())
                .unwrap_or(true);
            if open_control && let Err(error) = window::ensure_control_window(app.handle(), port) {
                let detail = error.to_string();
                let message = crate::i18n::text_with(
                    default_language,
                    "startup.windowFailed",
                    &[("detail", detail.as_str())],
                );
                abort_startup(app.handle(), message.as_str());
                return Ok(());
            }
            if let Err(error) = tray::create_tray(app.handle()) {
                let detail = error.to_string();
                let message = crate::i18n::text_with(
                    default_language,
                    "startup.windowFailed",
                    &[("detail", detail.as_str())],
                );
                abort_startup(app.handle(), message.as_str());
                return Ok(());
            }
            spawn_window_dispatcher(runtime.handle(), app.handle().clone(), window_receiver);
            spawn_tray_refresher(runtime.handle(), app.handle().clone());
            // 全局快捷键在事件循环启动后异步注册，避免启动阶段阻塞主线程。
            let shortcut_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                crate::shortcut::sync_global_shortcuts(&shortcut_app);
                if let Some(context) = shortcut_app.try_state::<window::WindowContext>() {
                    crate::shortcut::broadcast_shortcut_changed(&context.server);
                }
            });
            // 故障通知切回主线程弹故障窗，由用户选择重启、终止或按误报忽略。
            if let Some(mut faults) = server.take_faults() {
                let fault_app = app.handle().clone();
                runtime.spawn(async move {
                    while let Some(fault) = faults.recv().await {
                        let handle = fault_app.clone();
                        let _ = fault_app.run_on_main_thread(move || {
                            window::open_fault_dialog(&handle, fault);
                        });
                    }
                });
            }
            let _ = app.manage(BackgroundServices {
                _runtime: runtime,
                _server: server,
            });
            Ok(())
        });

    // macOS/iOS 可感知渲染进程崩溃：切回主线程记日志、重新加载页面并弹系统原生提示。
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let builder = builder.on_web_content_process_terminate(|webview| {
        let app = webview.app_handle().clone();
        let handle = app.clone();
        let label = webview.label().to_string();
        let _ = app.run_on_main_thread(move || {
            window::handle_renderer_crashed(&handle, &label);
        });
    });

    let app = match builder.build(tauri::generate_context!()) {
        Ok(value) => value,
        Err(err) => {
            eprintln!("error while building tauri application: {err}");
            return;
        }
    };
    // 托盘常驻：关闭全部窗口不退出应用；只有托盘“退出 CogX”显式携带退出码。
    app.run(|_app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, code, .. } = event
            && code.is_none()
        {
            api.prevent_exit();
        }
    });
}

// 启动早期界面语言：优先 settings.json 已保存语言，否则按系统 locale 兜底。
fn startup_language() -> cogx_core::contract::UiLanguage {
    let settings_path = platform::paths::global_cogx_root().join("settings.json");
    cogx_core::peek_saved_language(&settings_path).unwrap_or_else(platform::locale::system_language)
}

// 在常驻运行时上启动本地资源服务，返回已绑定端口的服务句柄。
fn start_local_server(
    runtime: &tokio::runtime::Runtime,
    app: &tauri::AppHandle,
    window_requests: Option<tokio::sync::mpsc::UnboundedSender<window::WindowRequest>>,
    default_language: cogx_core::contract::UiLanguage,
) -> anyhow::Result<ServerHandle> {
    let config = server_config(app, window_requests, default_language)?;
    runtime.block_on(server::start(config))
}

/// 组装服务配置：全局登记表与日志位于 `~/.cogx_global/`，随包资源统一来自仓库根 `assets/`。
fn server_config(
    app: &tauri::AppHandle,
    window_requests: Option<tokio::sync::mpsc::UnboundedSender<window::WindowRequest>>,
    default_language: cogx_core::contract::UiLanguage,
) -> anyhow::Result<ServerConfig> {
    let assets_root = resolve_assets_root()?;
    let host_root = assets_root.join("ui").join("built-in.origin");
    let base_style_path = assets_root.join("themes").join("cogx-base.css");
    let inject_script_path = assets_root
        .join("plugin-api")
        .join("plugin-api-http.min.js");
    let ipc_inject_script_path = assets_root.join("plugin-api").join("plugin-api-ipc.min.js");
    let types_path = assets_root.join("plugin-api").join("cogx.d.ts");
    let built_in_root = assets_root.join("plugins");
    let global_root = platform::paths::global_cogx_root();
    Ok(ServerConfig {
        host_root,
        base_style_path,
        built_in_root,
        inject_script_path,
        ipc_inject_script_path,
        log_root: global_root.join("logs"),
        workspace_registry_path: global_root.join("workspaces.json"),
        import_cache_root: global_root.join("cache").join("import"),
        cache_root: global_root.join("cache"),
        settings_path: global_root.join("settings.json"),
        launchers_path: global_root.join("launchers.json"),
        default_language,
        sources_root: global_root.join("sources"),
        docs_root: assets_root.join("doc"),
        types_path,
        state_sync_interval_ms: 10_000,
        state_sync_timeout_ms: 30_000,
        window_requests,
        app_handle: Some(app.clone()),
    })
}

// 启动前致命错误：写 stderr、弹系统原生提示并退出，不进入窗口阶段。
fn abort_startup(app: &tauri::AppHandle, message: &str) {
    eprintln!("[cogx] {message}");
    let _ = platform::prompt::show_native_alert(app, "CogX", message, "error");
    app.exit(0);
}

// 解析随包资源根目录：调试构建优先读仓库 assets，发布构建解压到 ~/.cogx_global/assets。
fn resolve_assets_root() -> anyhow::Result<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dev_root = manifest_dir.join("..").join("assets");
        if dev_root.is_dir() {
            return Ok(dev_root);
        }
    }
    let target = platform::paths::global_cogx_root().join("assets");
    assets::ensure_extracted(&target)?;
    Ok(target)
}

// 消费窗口请求并切回主线程执行真实窗口操作。
fn spawn_window_dispatcher(
    runtime: &tokio::runtime::Handle,
    app: tauri::AppHandle,
    mut receiver: UnboundedReceiver<window::WindowRequest>,
) {
    runtime.spawn(async move {
        while let Some(request) = receiver.recv().await {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                window::handle_window_request(&handle, request);
            });
        }
    });
}

// 低频比较托盘模型指纹，仅在内容变化时重建菜单，覆盖控制中心等外部入口引起的状态变化。
fn spawn_tray_refresher(runtime: &tokio::runtime::Handle, app: tauri::AppHandle) {
    runtime.spawn(async move {
        let mut last = tray::menu_fingerprint(&app);
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            let current = tray::menu_fingerprint(&app);
            if current == last {
                continue;
            }
            last = current;
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                tray::refresh_menu(&handle);
            });
        }
    });
}

// ============================================================================
// 测试辅助模块
// ============================================================================

#[cfg(test)]
pub(crate) mod test_support;
