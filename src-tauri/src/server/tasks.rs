//! 本地服务后台任务：定时回调分发与插件页面状态同步超时监测。

use std::sync::Arc;
use std::time::Duration;

use cogx_core::contract::EventName;
use cogx_core::contract::PluginFaultKind;
use cogx_core::time::now_unix_ms;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::server::push::encode_push;
use crate::state::ServerState;

/// 定时回调推送使用的保留事件名，与注入脚本侧常量保持一致。
const TIMER_PUSH_EVENT: &str = "_cogx_timer";

/// 定时回调分发：把后台计时线程产出的到期项编码成推送帧，投递到绑定页面连接。
pub(super) fn spawn_timer_dispatcher(
    state: Arc<ServerState>,
    mut receiver: UnboundedReceiver<cogx_core::TimerFire>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let event = match EventName::parse(TIMER_PUSH_EVENT) {
            Ok(value) => value,
            Err(_) => return,
        };
        while let Some(fire) = receiver.recv().await {
            let data = json!({
                "id": fire.id,
                "now": fire.now_ms,
                "elapsed": fire.elapsed_ms,
                "missed": fire.missed,
            });
            let encoded = match encode_push(&event, data, false, &[]) {
                Ok(value) => value,
                Err(error) => {
                    state.logger().log_system(
                        "warn",
                        None,
                        None,
                        "timer.push",
                        "INTERNAL",
                        Some(error.to_string().as_str()),
                    );
                    continue;
                }
            };
            state.send_frame(fire.connection_id, encoded);
        }
    })
}

/// 插件页面状态同步监测：只检查可见顶层连接是否长时间未同步状态，超时只报故障不关闭插件。
pub(super) fn spawn_state_sync_monitor(state: Arc<ServerState>, timeout_ms: u64) -> JoinHandle<()> {
    let tick_ms = (timeout_ms / 2).max(10);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(tick_ms));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let now = now_unix_ms();
            let faults = state
                .connections()
                .poll_page_state_timeouts(now, timeout_ms as i64);
            for connection in faults {
                let target = {
                    let tokens = state
                        .tokens()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    tokens.lookup_by_connection(connection).and_then(|entry| {
                        let workspace_id = entry.workspace_id.clone()?;
                        let plugin_id = entry.plugin_id()?;
                        let domain = entry.domain()?;
                        Some((workspace_id, plugin_id, domain))
                    })
                };
                if let Some((workspace_id, plugin_id, domain)) = target {
                    state.report_fault(
                        PluginFaultKind::PageStateTimeout,
                        workspace_id,
                        plugin_id,
                        domain,
                        "plugin page state sync timed out",
                    );
                }
            }
        }
    })
}
