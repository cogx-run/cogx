//! 工作区生命周期：统一导出启动计划与看护入口，查询/开关/管理拆分子模块。

use crate::Token;
use crate::contract::InstanceState;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::time::elapsed_ms_since;
use std::time::Duration;

mod manage;
mod open;
mod query;

/// 启动流程的打开计划：要打开的工作区顺序与是否显示控制中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupPlan {
    /// 按启动偏好计算出的工作区打开顺序。
    pub workspace_ids: Vec<WorkspaceId>,
    /// 本次启动是否需要展示控制中心窗口。
    pub show_control_window: bool,
}

/// 启动阶段看护：超时未完成内部 ready 握手只记录故障并通知窗口层，不自动关闭插件。
///
/// 超时检查通过 Core 延迟任务在 Core 线程执行，不另起后台线程持有运行时。
pub(super) fn spawn_ready_timeout(
    state: &CoreRuntime,
    domain: String,
    expected_token: Token,
    expected_launch_id: u64,
    timeout_secs: u64,
) {
    let delay = Duration::from_secs(timeout_secs);
    state.schedule_after(delay, move |core| {
        let target = {
            let tokens = lock_recover(&core.tokens);
            match tokens.find_by_domain(&domain) {
                Some((token, entry))
                    if token == expected_token
                        && entry.launch_id() == Some(expected_launch_id)
                        && entry.state() == Some(InstanceState::Loading) =>
                {
                    match (
                        entry.workspace_id().cloned(),
                        entry.plugin_id(),
                        entry.started_at(),
                    ) {
                        (Some(workspace_id), Some(plugin_id), Some(started_at)) => {
                            Some((workspace_id, plugin_id, started_at))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        };
        let Some((workspace_id, plugin_id, started_at)) = target else {
            return;
        };
        let elapsed = elapsed_ms_since(started_at);
        core.logger.log_startup(
            "error",
            &workspace_id,
            &plugin_id,
            "plugin_api_ready",
            elapsed,
            Some("ready handshake timed out"),
            started_at,
        );
        core.report_fault(
            crate::contract::PluginFaultKind::ReadyTimeout,
            workspace_id,
            plugin_id,
            domain,
            "ready handshake timed out",
        );
    });
}
