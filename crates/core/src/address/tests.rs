// 本模块单元测试：覆盖地址与窗口标签推导。

use super::CONTROL_WINDOW_LABEL;
use super::confirm_window_label;
use super::control_url;
use super::fault_window_label;
use super::notification_window_label;
use super::solo_url;
use super::solo_window_label;
use super::weblet_window_label;
use super::workspace_domain;
use super::workspace_label;
use super::workspace_url;
use crate::contract::PluginName;
use crate::contract::WorkspaceId;

// 覆盖：控制中心与工作区主窗地址、标签符合约定，工作区落在自身短 ID 域并带窗口标签。
#[test]
fn builds_host_window_urls_and_labels() -> anyhow::Result<()> {
    assert_eq!(CONTROL_WINDOW_LABEL, "control");
    assert_eq!(
        control_url(51234),
        "http://cogx.localhost:51234/control.html"
    );
    let workspace_id = WorkspaceId::parse("w-00")?;
    assert_eq!(workspace_domain(&workspace_id), "w-00.localhost");
    assert_eq!(workspace_label(&workspace_id), "workspace-w-00");
    assert_eq!(
        workspace_url(51234, &workspace_id),
        "http://w-00.localhost:51234/workspace.html?workspace=w-00&window_label=workspace-w-00"
    );
    Ok(())
}

// 覆盖：Solo 窗口标签只用安全字符，URL 指向插件域根路径。
#[test]
fn builds_solo_window_label_and_url() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("desk-pet")?;
    assert_eq!(
        solo_window_label(&workspace_id, &plugin_name),
        "solo-w-00-desk-pet"
    );
    assert_eq!(
        weblet_window_label(&workspace_id, &plugin_name),
        "weblet-w-00-desk-pet"
    );
    assert_eq!(
        solo_url(51234, "desk-pet.local.w-00"),
        "http://desk-pet.local.w-00:51234/"
    );
    Ok(())
}

// 覆盖：通知与确认浮窗标签按编号生成稳定前缀。
#[test]
fn builds_dialog_window_labels() {
    assert_eq!(notification_window_label("n-1"), "notify-n-1");
    assert_eq!(confirm_window_label("n-2"), "confirm-n-2");
    assert_eq!(fault_window_label("n-3"), "fault-n-3");
}
