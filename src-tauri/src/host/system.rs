// 系统接入 API：开机自启开关（控制中心专属）。

use std::sync::Arc;

use cogx_core::contract::AutostartResult;
use cogx_core::contract::SystemAutostartSetParams;
use cogx_core::contract::SystemProxyResult;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 读取当前系统手动代理地址。
pub(super) async fn handle_system_proxy_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let _ = state;
    let proxy = crate::platform::proxy::system_proxy()?;
    result_value(SystemProxyResult { proxy })
}

/// 读取当前开机自启状态。
pub(super) async fn handle_system_autostart_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let _ = state;
    let enabled = crate::platform::autostart::is_enabled()?;
    result_value(AutostartResult { enabled })
}

/// 开启或关闭开机自启；立即生效并返回最新状态。
pub(super) async fn handle_system_autostart_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SystemAutostartSetParams = parse_params(params, "system.set_autostart")?;
    crate::platform::autostart::set_enabled(parsed.enabled)?;
    state.logger().log_system(
        "info",
        None,
        None,
        "system.autostart",
        if parsed.enabled {
            "ENABLED"
        } else {
            "DISABLED"
        },
        None,
    );
    result_value(AutostartResult {
        enabled: parsed.enabled,
    })
}
