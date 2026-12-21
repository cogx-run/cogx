// 本模块单元测试：覆盖地址与窗口标签推导。

use super::CONTROL_WINDOW_LABEL;
use super::auth_window_label;
use super::confirm_window_label;
use super::control_url;
use super::dock_window_url;
use super::fault_window_label;
use super::notification_window_label;
use super::preset_window_url;
use super::solo_url;
use super::solo_window_label;
use super::weblet_window_label;
use super::workspace_label;
use super::workspace_url;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

// 覆盖：宿主页面统一落在 cogx.localhost，并带工作区/预设定位参数。
#[test]
fn builds_host_window_urls_and_labels() -> anyhow::Result<()> {
    assert_eq!(CONTROL_WINDOW_LABEL, "control");
    assert_eq!(
        control_url(51234),
        "http://cogx.localhost:51234/control.html"
    );
    let workspace_id = WorkspaceId::parse("w-00")?;
    let preset_id = PresetId::parse("p-00")?;
    assert_eq!(workspace_label(&workspace_id), "workspace-w-00");
    assert_eq!(
        workspace_url(51234, &workspace_id),
        "http://cogx.localhost:51234/workspace.html?workspace=w-00&window_label=workspace-w-00"
    );
    assert_eq!(
        dock_window_url(51234, &workspace_id),
        "http://cogx.localhost:51234/dock.html?workspace=w-00&window_label=dock-w-00"
    );
    assert_eq!(
        preset_window_url(51234, &workspace_id, &preset_id),
        "http://cogx.localhost:51234/presets.html?workspace=w-00&preset=p-00&window_label=preset-w-00-p-00"
    );
    Ok(())
}

// 覆盖：Solo 窗口标签只用安全字符，URL 仍指向插件域根路径。
#[test]
fn builds_solo_window_label_and_url() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.desk-pet")?;
    assert_eq!(
        solo_window_label(&workspace_id, &plugin_id),
        "solo-w-00-local-desk-pet"
    );
    assert_eq!(
        weblet_window_label(&workspace_id, &plugin_id),
        "weblet-w-00-local-desk-pet"
    );
    let mounted = PluginId::parse("mount-0123456789abcdef0123456789abcdef.desk-pet")?;
    assert_ne!(
        weblet_window_label(&workspace_id, &plugin_id),
        weblet_window_label(&workspace_id, &mounted)
    );
    assert_eq!(
        solo_url(51234, "desk-pet.local.w-00"),
        "http://desk-pet.local.w-00:51234/"
    );
    Ok(())
}

// 覆盖：通知、确认、故障与授权提示窗标签按稳定前缀生成。
#[test]
fn builds_dialog_window_labels() -> anyhow::Result<()> {
    assert_eq!(notification_window_label("n-1"), "notify-n-1");
    assert_eq!(confirm_window_label("n-2"), "confirm-n-2");
    assert_eq!(fault_window_label("n-3"), "fault-n-3");
    let workspace_id = WorkspaceId::parse("w-00")?;
    let source = SourceId::parse("local")?;
    let plugin_name = PluginName::parse("pet")?;
    assert_eq!(
        auth_window_label(&workspace_id, &source, &plugin_name),
        "auth-w-00-local-pet"
    );
    Ok(())
}
