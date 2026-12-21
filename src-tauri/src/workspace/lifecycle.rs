//! 工作区生命周期：统一导出启动计划与看护入口，查询/开关/管理拆分子模块。

use crate::state::ServerState;
use cogx_core::Token;
use cogx_core::contract::InstanceState;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::elapsed_ms_since;
use std::sync::Arc;

mod manage;
mod open;
mod query;

/// 启动流程的打开计划：要打开的工作区顺序与是否显示控制中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartupPlan {
    /// 按启动偏好计算出的工作区打开顺序。
    pub workspace_ids: Vec<WorkspaceId>,
    /// 本次启动是否需要展示控制中心窗口。
    pub show_control_window: bool,
}

// 插件展示名称：标题为空时回退插件名。
fn plugin_title(title: &str, plugin_name: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        plugin_name.to_string()
    } else {
        trimmed.to_string()
    }
}

/// 启动阶段看护：超时未完成内部 ready 握手只记录故障并通知窗口层，不自动关闭插件。
pub(super) fn spawn_ready_timeout(
    state: Arc<ServerState>,
    domain: String,
    expected_token: Token,
    timeout_secs: u64,
) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(timeout_secs)).await;
        let target = {
            let tokens = state
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match tokens.find_by_domain(&domain) {
                Some((token, entry))
                    if token == expected_token && entry.state == Some(InstanceState::Loading) =>
                {
                    match (
                        entry.workspace_id.clone(),
                        entry.plugin_id(),
                        entry.started_at,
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
        state.logger.log_startup(
            "error",
            &workspace_id,
            &plugin_id,
            "cogx_api_ready",
            elapsed,
            Some("ready handshake timed out"),
            started_at,
        );
        state.report_fault(
            cogx_core::contract::PluginFaultKind::ReadyTimeout,
            workspace_id,
            plugin_id,
            domain,
            "ready handshake timed out",
        );
    });
}
