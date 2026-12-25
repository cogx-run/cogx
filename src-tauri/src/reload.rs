//! 自动重载轮询：监听开启了 `auto_reload` 的插件目录，文件变化后向运行中实例推送 `_cogx_reload`。
//!
//! 只读取目标目录体积与最近修改时间，不写入插件目录；插件未运行时不推送也不报错。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::directory_stats;
use cogx_core::runtime::WorkspaceRuntime;
use serde_json::Value;
use tokio::task::JoinHandle;

use crate::state::ServerState;

/// 自动重载目录轮询间隔（毫秒）。
pub const AUTO_RELOAD_POLL_MS: u64 = 200;

/// 监听键：工作区 + 插件标识。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ReloadKey {
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
}

/// 一个待监听的插件目录。
struct WatchTarget {
    key: ReloadKey,
    directory: PathBuf,
}

/// 目录快照：总字节数与最近修改时间，任一变化都触发刷新。
type DirectorySignature = (u64, Option<i64>);

/// 启动自动重载后台轮询任务；随服务句柄释放中止。
///
/// 每轮扫描与 Core 查询都放到阻塞线程执行，避免目录遍历阻塞异步运行时工作线程。
pub fn spawn_auto_reload_watcher(state: Arc<ServerState>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut snapshots: HashMap<ReloadKey, DirectorySignature> = HashMap::new();
        let mut ticker = tokio::time::interval(Duration::from_millis(AUTO_RELOAD_POLL_MS));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let poll_state = Arc::clone(&state);
            let previous = std::mem::take(&mut snapshots);
            let result = tokio::task::spawn_blocking(move || {
                let mut next = previous;
                poll_once(&poll_state, &mut next);
                next
            })
            .await;
            match result {
                Ok(next) => snapshots = next,
                Err(error) => {
                    let message = format!("auto reload poll task failed: {error}");
                    state.logger().log_system(
                        "warn",
                        None,
                        None,
                        "plugin.reload",
                        "POLL_FAILED",
                        Some(message.as_str()),
                    );
                }
            }
        }
    })
}

// 单轮轮询：收集目标目录、比较快照并触发变化项，同时清理已关闭的监听项。
fn poll_once(state: &ServerState, snapshots: &mut HashMap<ReloadKey, DirectorySignature>) {
    let targets = collect_targets(state);
    let mut next: HashMap<ReloadKey, DirectorySignature> = HashMap::new();
    for target in targets {
        let signature = match directory_stats(&target.directory) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let changed = match snapshots.get(&target.key) {
            Some(previous) => *previous != signature,
            None => false,
        };
        if changed {
            trigger_reload(state, &target.key);
        }
        next.insert(target.key, signature);
    }
    *snapshots = next;
}

// 收集当前已打开工作区里开启自动重载且已安装的插件目录（本地私有与挂载源均可）。
fn collect_targets(state: &ServerState) -> Vec<WatchTarget> {
    state
        .core
        .call_blocking(|core| {
            let runtimes: Vec<Arc<WorkspaceRuntime>> = {
                let workspaces = core.workspace().runtimes();
                workspaces.values().cloned().collect()
            };
            let mut targets: Vec<WatchTarget> = Vec::new();
            for runtime in runtimes {
                let entries = runtime.entries_snapshot();
                for entry in entries {
                    if !entry.auto_reload {
                        continue;
                    }
                    let plugin_id = entry.plugin_id();
                    let Some(scanned) = runtime.scanned_plugin(&plugin_id) else {
                        continue;
                    };
                    targets.push(WatchTarget {
                        key: ReloadKey {
                            workspace_id: runtime.record().workspace_id.clone(),
                            plugin_id,
                        },
                        directory: scanned.directory.clone(),
                    });
                }
            }
            targets
        })
        .unwrap_or_default()
}

// 向运行中实例的全部页面连接推送内部 reload 事件并写系统日志。
fn trigger_reload(state: &ServerState, key: &ReloadKey) {
    let workspace_id = key.workspace_id.clone();
    let plugin_id = key.plugin_id.clone();
    if let Err(error) = state.core.call_blocking(move |core| {
        if !core.has_plugin_instance(&workspace_id, &plugin_id) {
            return;
        }
        core.push_plugin_event_to_instance(
            &workspace_id,
            &plugin_id,
            cogx_core::contract::PLUGIN_INTERNAL_RELOAD_EVENT,
            Value::Null,
        );
        core.logger().log_system(
            "info",
            Some(&workspace_id),
            Some(&plugin_id),
            "plugin.reload",
            "RELOADED",
            Some("trigger=auto"),
        );
    }) {
        crate::state::log_core_call_failure(state, "plugin.reload", &error);
    }
}
