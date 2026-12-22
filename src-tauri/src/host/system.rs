// 系统接入 API：网络代理配置与开机自启开关（控制中心专属）。

use std::sync::Arc;

use cogx_core::contract::SystemAutostartSetParams;
use cogx_core::contract::SystemProxySetParams;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// 读取当前网络代理配置；未配置时为 null。
pub(super) fn handle_system_proxy_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let settings = state.settings().get();
    Ok(json!({ "proxy": settings.network_proxy }))
}

/// 设置或清除网络代理；地址必须是 http/https/socks5/socks5h 协议。
pub(super) fn handle_system_proxy_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SystemProxySetParams = parse_params(params, "system.proxy.set")?;
    let updated = state.settings().set_network_proxy(parsed.proxy)?;
    state.logger().log_system(
        "info",
        None,
        None,
        "system.proxy",
        "UPDATED",
        Some(if updated.network_proxy.is_some() {
            "proxy=set"
        } else {
            "proxy=cleared"
        }),
    );
    Ok(json!({ "proxy": updated.network_proxy }))
}

/// 读取当前开机自启状态。
pub(super) fn handle_system_autostart_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let _ = state;
    let enabled = crate::platform::autostart::is_enabled()?;
    Ok(json!({ "enabled": enabled }))
}

/// 开启或关闭开机自启；立即生效并返回最新状态。
pub(super) fn handle_system_autostart_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SystemAutostartSetParams = parse_params(params, "system.autostart.set")?;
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
    Ok(json!({ "enabled": parsed.enabled }))
}
