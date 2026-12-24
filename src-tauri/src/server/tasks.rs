//! 本地服务后台任务：定时回调分发与插件页面状态同步超时监测。

use std::sync::Arc;
use std::time::Duration;

use cogx_core::TimerKind;
use cogx_core::TimerOwner;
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

/// 主题时间表内部调度域，与插件定时器共用同一个计时服务。
const THEME_SCHEDULE_DOMAIN: &str = "internal.theme_schedule";

/// 主题时间表内部调度任务编号。
const THEME_SCHEDULE_TIMER_ID: u64 = 1;

/// 定时回调分发：把后台计时线程产出的到期项编码成推送帧，投递到绑定页面连接；
/// 内部任务直接交给对应处理器，不经过页面推送。
pub(super) fn spawn_timer_dispatcher(
    state: Arc<ServerState>,
    mut receiver: UnboundedReceiver<cogx_core::TimerFire>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let event = match EventName::parse(TIMER_PUSH_EVENT) {
            Ok(value) => value,
            Err(_) => return,
        };
        // 启动先按当前时间套用一次主题时间表，再对齐到下一个整分钟持续检查。
        apply_theme_schedules(&state, now_unix_ms()).await;
        schedule_next_theme_tick(&state);
        while let Some(fire) = receiver.recv().await {
            match fire.owner {
                TimerOwner::Internal => {
                    if fire.domain == THEME_SCHEDULE_DOMAIN {
                        apply_theme_schedules(&state, fire.now_ms).await;
                        schedule_next_theme_tick(&state);
                    }
                }
                TimerOwner::Plugin { connection_id, .. } => {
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
                    if let Err(error) = state
                        .core
                        .call(move |core| core.send_frame(connection_id, encoded))
                        .await
                    {
                        state.logger().log_system(
                            "error",
                            None,
                            None,
                            "timer.push",
                            "INTERNAL",
                            Some(error.to_string().as_str()),
                        );
                        break;
                    }
                }
            }
        }
    })
}

// 通过 Core 队列按当前时间套用一次主题时间表。
async fn apply_theme_schedules(state: &ServerState, now_ms: i64) {
    if let Err(error) = state
        .core
        .call(move |core| core.apply_theme_schedules(now_ms))
        .await
    {
        state.logger().log_system(
            "error",
            None,
            None,
            "theme.schedule",
            "INTERNAL",
            Some(error.to_string().as_str()),
        );
    }
}

// 注册下一个整分钟到期的内部定时任务；注册失败只记日志，不影响插件定时器。
fn schedule_next_theme_tick(state: &ServerState) {
    let Some(timers) = state.timers() else {
        return;
    };
    let next_ms = next_minute_boundary_ms(now_unix_ms());
    if let Err(error) = timers.register_internal(
        THEME_SCHEDULE_DOMAIN,
        THEME_SCHEDULE_TIMER_ID,
        TimerKind::At { time_ms: next_ms },
    ) {
        state.logger().log_system(
            "warn",
            None,
            None,
            "theme.schedule",
            "REGISTER_FAILED",
            Some(error.to_string().as_str()),
        );
    }
}

// 计算下一个整分钟边界（Unix 毫秒）；当前正好在边界时取下一分钟。
fn next_minute_boundary_ms(now_ms: i64) -> i64 {
    let current_minute = now_ms.div_euclid(60_000);
    current_minute.saturating_add(1).saturating_mul(60_000)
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
            let result = state
                .core
                .call(move |core| {
                    let now = now_unix_ms();
                    let faults = core
                        .connections()
                        .poll_page_state_timeouts(now, timeout_ms as i64);
                    for connection in faults {
                        let target = {
                            let tokens = core
                                .tokens()
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            tokens.lookup_by_connection(connection).and_then(|entry| {
                                let workspace_id = entry.workspace_id().cloned()?;
                                let plugin_id = entry.plugin_id()?;
                                let domain = entry.domain()?;
                                Some((workspace_id, plugin_id, domain))
                            })
                        };
                        if let Some((workspace_id, plugin_id, domain)) = target {
                            core.report_fault(
                                PluginFaultKind::PageStateTimeout,
                                workspace_id,
                                plugin_id,
                                domain,
                                "plugin page state sync timed out",
                            );
                        }
                    }
                })
                .await;
            if let Err(error) = result {
                state.logger().log_system(
                    "error",
                    None,
                    None,
                    "state_sync",
                    "INTERNAL",
                    Some(error.to_string().as_str()),
                );
                break;
            }
        }
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::next_minute_boundary_ms;

    // 覆盖：整分钟边界计算在任意时刻都指向下一个整分钟。
    #[test]
    fn computes_next_minute_boundary() {
        assert_eq!(next_minute_boundary_ms(0), 60_000);
        assert_eq!(next_minute_boundary_ms(1), 60_000);
        assert_eq!(next_minute_boundary_ms(59_999), 60_000);
        assert_eq!(next_minute_boundary_ms(60_000), 120_000);
        assert_eq!(next_minute_boundary_ms(60_001), 120_000);
    }
}
