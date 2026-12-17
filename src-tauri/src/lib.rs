pub mod log;
pub mod server;
pub mod state;

use std::path::PathBuf;

use anyhow::Context;
use cogx_core::contract::WorkspaceId;
use server::ServerConfig;
use server::ServerHandle;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 批次 1：先起本地服务拿到端口，再创建窗口；服务起不来直接停，不降级。
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("本地服务运行时创建失败，已停止启动：{error}");
            return;
        }
    };
    let server = match start_local_server(&runtime) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("本地服务启动失败，已停止启动：{error}");
            return;
        }
    };
    println!("CogX 本地服务: http://cogx.localhost:{}/", server.port);
    for url in &server.plugin_urls {
        println!("插件页面: {url}");
    }

    // 运行时与服务句柄在 Tauri 事件循环结束前保持存活。
    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .run(tauri::generate_context!())
    {
        eprintln!("error while running tauri application: {err}");
    }
    drop(server);
    drop(runtime);
}

// 在常驻运行时上启动本地资源服务，返回已绑定端口的服务句柄。
fn start_local_server(runtime: &tokio::runtime::Runtime) -> anyhow::Result<ServerHandle> {
    let config = batch1_config()?;
    runtime.block_on(server::start(config))
}

/// 批次 1 的临时配置：工作区根从 `COGX_WORKSPACE` 读取，插件扫描 `<工作区>/.cogx/plugins`。
fn batch1_config() -> anyhow::Result<ServerConfig> {
    let workspace_root = match std::env::var("COGX_WORKSPACE") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => std::env::current_dir()
            .context("failed to read current directory")?
            .join(".cogx-dev"),
    };
    let plugins_root = workspace_root.join(".cogx").join("plugins");
    let workspace_id = WorkspaceId::parse("w-00")?;
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let host_root = manifest_dir
        .join("..")
        .join("frontend")
        .join("views")
        .join("dist");
    let inject_script_path = manifest_dir
        .join("..")
        .join("frontend")
        .join("cogx-api")
        .join("dist")
        .join("cogx-http.min.js");
    let log_root = global_log_root();
    Ok(ServerConfig {
        workspace_id,
        plugins_root,
        host_root,
        inject_script_path,
        log_root,
        // 批次 1 临时实例表在启动时即登记全部手写插件，等待浏览器手动打开；
        // 给足验收窗口，批次 4 实例随窗口创建后恢复 5 秒标准超时。
        ready_timeout_secs: 300,
    })
}

// 解析全局日志根目录：优先 HOME，其次 USERPROFILE，最后退回系统临时目录。
fn global_log_root() -> PathBuf {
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
        Some(directory) => directory.join(".cogx_global").join("logs"),
        None => std::env::temp_dir().join(".cogx_global").join("logs"),
    }
}
