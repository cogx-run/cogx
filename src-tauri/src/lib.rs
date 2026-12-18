pub mod log;
pub mod server;
pub mod state;

use std::path::PathBuf;

use anyhow::Context;
use cogx_core::contract::WorkspaceId;
use server::ServerConfig;
use server::ServerHandle;
use tauri::Manager;

/// 宿主后台服务句柄：随 Tauri 应用生命周期存活，退出时一并释放。
struct BackgroundServices {
    /// 常驻多线程运行时，承载本地 HTTP/WS 服务与后台任务。
    _runtime: tokio::runtime::Runtime,
    /// 本地资源服务句柄，持有端口、监听任务与心跳任务。
    _server: ServerHandle,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 应用单实例是硬要求：单实例插件必须最先注册。
    // 第二个进程在插件初始化阶段就把参数转交给已运行实例并退出，不会进入 setup，
    // 因此在任何磁盘写入之前结束，不碰工作区文件、配置或日志。
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, args, cwd| {
            // 批次 2 只接收并输出转交参数；动作解析与执行在批次 13 接入。
            println!("[cogx] second instance forwarded arguments: {args:?} (cwd: {cwd})");
        }))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // 单实例检查通过后才启动运行时与本地服务；服务起不来直接停，不降级。
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|error| {
                    std::io::Error::other(format!("本地服务运行时创建失败：{error}"))
                })?;
            let mut server = start_local_server(&runtime)
                .map_err(|error| std::io::Error::other(format!("本地服务启动失败：{error}")))?;
            println!("CogX 本地服务: http://cogx.localhost:{}/", server.port);
            for url in &server.plugin_urls {
                println!("插件页面: {url}");
            }
            // 窗口层接入前先消费故障通知，避免无界通道积压；后续换成弹窗调度。
            if let Some(mut faults) = server.take_faults() {
                runtime.spawn(async move {
                    while let Some(fault) = faults.recv().await {
                        println!(
                            "[cogx] plugin fault: {:?} {} {}",
                            fault.kind, fault.plugin_id, fault.message
                        );
                    }
                });
            }
            let _ = app.manage(BackgroundServices {
                _runtime: runtime,
                _server: server,
            });
            Ok(())
        });

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("error while running tauri application: {err}");
    }
}

// 在常驻运行时上启动本地资源服务，返回已绑定端口的服务句柄。
fn start_local_server(runtime: &tokio::runtime::Runtime) -> anyhow::Result<ServerHandle> {
    let config = batch1_config()?;
    runtime.block_on(server::start(config))
}

/// 窗口层接入前的临时配置：工作区根从 `COGX_WORKSPACE` 读取，插件扫描 `<工作区>/.cogx/plugins`。
fn batch1_config() -> anyhow::Result<ServerConfig> {
    let workspace_root = match std::env::var("COGX_WORKSPACE") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => std::env::current_dir()
            .context("failed to read current directory")?
            .join(".cogx-dev"),
    };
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
        workspace_root,
        host_root,
        inject_script_path,
        log_root,
        // 批次 1 临时实例表在启动时即登记全部手写插件，等待浏览器手动打开；
        // 给足验收窗口，批次 4 实例随窗口创建后恢复 5 秒标准超时。
        ready_timeout_secs: 300,
        heartbeat_interval_ms: 10_000,
        heartbeat_timeout_ms: 30_000,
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

// ============================================================================
// 测试辅助模块
// ============================================================================

#[cfg(test)]
pub(crate) mod test_support;
