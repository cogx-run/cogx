pub mod continuous_clock;
pub mod host;
pub mod injection;
pub mod ipc;
pub mod metrics;
pub mod native_prompt;
pub mod notify;
pub mod reload;
pub mod server;
pub mod state;
pub mod timer;
pub mod tray;
pub mod window;
pub mod workspace;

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
        .invoke_handler(tauri::generate_handler![
            ipc::cogx_ipc,
            ipc::cogx_ipc_open,
            ipc::cogx_eval_script
        ])
        .setup(|app| {
            // 平台准入检测在启动本地服务与创建窗口之前执行；不达标用系统原生提示后退出。
            if let Err(message) = native_prompt::check_platform_baseline() {
                eprintln!("[cogx] platform baseline check failed: {message}");
                let _ = native_prompt::show_native_alert(app.handle(), "CogX", &message, "error");
                app.handle().exit(0);
                return Ok(());
            }
            // 单实例检查通过后才启动运行时与本地服务；服务起不来直接停，不降级。
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|error| {
                    std::io::Error::other(format!("failed to create local server runtime: {error}"))
                })?;
            let (window_sender, window_receiver) = unbounded_channel();
            let mut server = start_local_server(&runtime, app.handle(), Some(window_sender))
                .map_err(|error| {
                    std::io::Error::other(format!("failed to start local server: {error}"))
                })?;
            let port = server.port;
            println!("CogX local server: http://cogx.localhost:{port}/");
            // 窗口上下文同时服务窗口请求、Solo 窗口事件与托盘动作。
            app.manage(window::WindowContext::new(port, Arc::clone(&server.state)));
            app.manage(ipc::IpcRuntime::default());
            // 是否显示控制中心由启动偏好决定；要打开的工作区主窗已由服务端排入窗口请求队列。
            if server.state.should_open_startup_control() {
                window::ensure_control_window(app.handle(), port).map_err(|error| {
                    std::io::Error::other(format!("failed to create control window: {error}"))
                })?;
            }
            tray::create_tray(app.handle()).map_err(|error| {
                std::io::Error::other(format!("failed to create system tray: {error}"))
            })?;
            spawn_window_dispatcher(runtime.handle(), app.handle().clone(), window_receiver);
            spawn_tray_refresher(runtime.handle(), app.handle().clone());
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

// 在常驻运行时上启动本地资源服务，返回已绑定端口的服务句柄。
fn start_local_server(
    runtime: &tokio::runtime::Runtime,
    app: &tauri::AppHandle,
    window_requests: Option<tokio::sync::mpsc::UnboundedSender<window::WindowRequest>>,
) -> anyhow::Result<ServerHandle> {
    let config = server_config(app, window_requests)?;
    runtime.block_on(server::start(config))
}

/// 组装服务配置：全局登记表与日志位于 `~/.cogx_global/`，宿主资源来自前端构建产物。
fn server_config(
    app: &tauri::AppHandle,
    window_requests: Option<tokio::sync::mpsc::UnboundedSender<window::WindowRequest>>,
) -> anyhow::Result<ServerConfig> {
    let (host_root, inject_script_path, ipc_inject_script_path) = resolve_host_assets(app)?;
    let built_in_root = resolve_built_in_root(app)?;
    let global_root = global_cogx_root();
    Ok(ServerConfig {
        host_root,
        built_in_root,
        inject_script_path,
        ipc_inject_script_path,
        log_root: global_root.join("logs"),
        workspace_registry_path: global_root.join("workspaces.json"),
        import_cache_root: global_root.join("cache").join("import"),
        cache_root: global_root.join("cache"),
        settings_path: global_root.join("settings.json"),
        sources_root: global_root.join("sources"),
        ready_timeout_secs: server::READY_TIMEOUT_SECS,
        state_sync_interval_ms: 10_000,
        state_sync_timeout_ms: 30_000,
        window_requests,
        app_handle: Some(app.clone()),
    })
}

// 解析宿主资源目录与注入脚本：开发环境用仓库构建产物，安装包用打包资源。
fn resolve_host_assets(app: &tauri::AppHandle) -> anyhow::Result<(PathBuf, PathBuf, PathBuf)> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dev_host = manifest_dir
        .join("..")
        .join("frontend")
        .join("views")
        .join("dist");
    let dev_inject = manifest_dir
        .join("..")
        .join("frontend")
        .join("cogx-api")
        .join("dist")
        .join("cogx-http.min.js");
    let dev_ipc_inject = manifest_dir
        .join("..")
        .join("frontend")
        .join("cogx-api")
        .join("dist")
        .join("cogx-ipc.min.js");
    if dev_inject.is_file() && dev_ipc_inject.is_file() && dev_host.is_dir() {
        return Ok((dev_host, dev_inject, dev_ipc_inject));
    }
    let resource_dir = app.path().resource_dir()?;
    let resource_host = resource_dir
        .join("_up_")
        .join("frontend")
        .join("views")
        .join("dist");
    let resource_inject = resource_dir
        .join("_up_")
        .join("frontend")
        .join("cogx-api")
        .join("dist")
        .join("cogx-http.min.js");
    let resource_ipc_inject = resource_dir
        .join("_up_")
        .join("frontend")
        .join("cogx-api")
        .join("dist")
        .join("cogx-ipc.min.js");
    Ok((resource_host, resource_inject, resource_ipc_inject))
}

// 解析随客户端打包的内置插件源码根目录：开发环境读仓库 built-in，安装包读资源目录 built-in。
fn resolve_built_in_root(app: &tauri::AppHandle) -> anyhow::Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dev_built_in = manifest_dir.join("..").join("built-in");
    if dev_built_in.is_dir() {
        return Ok(dev_built_in);
    }
    let resource_dir = app.path().resource_dir()?;
    Ok(resource_dir.join("_up_").join("built-in"))
}

// 解析全局保留区目录：优先 HOME，其次 USERPROFILE，最后退回系统临时目录。
fn global_cogx_root() -> PathBuf {
    let home = match std::env::var("HOME") {
        Ok(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => None,
    };
    let home = match home {
        Some(value) => Some(value),
        None => match std::env::var("USERPROFILE") {
            Ok(value) if !value.is_empty() => Some(PathBuf::from(value)),
            _ => None,
        },
    };
    match home {
        Some(directory) => directory.join(".cogx_global"),
        None => std::env::temp_dir().join(".cogx_global"),
    }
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
