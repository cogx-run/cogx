// 本模块单元测试：覆盖作用域推导、方法校验与广播过滤规则。

use super::HostScope;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::identity::TokenIdentity;
use crate::identity::WindowKind;
use serde_json::json;

// 覆盖：作用域由令牌身份推导，插件令牌与残缺身份返回 None。
#[test]
fn derives_scope_from_token_identity() -> anyhow::Result<()> {
    let control = TokenIdentity::control("control".to_string());
    assert_eq!(HostScope::from_identity(&control), Some(HostScope::Control));
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_identity = TokenIdentity::host_window(
        "workspace-w-00".to_string(),
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    );
    assert_eq!(
        HostScope::from_identity(&workspace_identity),
        Some(HostScope::Workspace(workspace_id.clone()))
    );
    let missing_subject = TokenIdentity::host_window(
        "notify-n-1".to_string(),
        WindowKind::DialogNotify,
        None,
        None,
    );
    assert_eq!(HostScope::from_identity(&missing_subject), None);
    let plugin_identity = TokenIdentity::plugin(
        workspace_id,
        SourceId::local(),
        PluginName::parse("demo")?,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    );
    assert_eq!(HostScope::from_identity(&plugin_identity), None);
    Ok(())
}

// 覆盖：工作区作用域拒绝全局方法与跨工作区参数，允许本工作区插件与自身开发工具。
#[test]
fn workspace_scope_enforces_method_and_workspace_id() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let scope = HostScope::Workspace(workspace_id.clone());
    let identity = TokenIdentity::host_window(
        "workspace-w-00".to_string(),
        WindowKind::Workspace,
        Some(workspace_id),
        None,
    );
    assert!(
        scope
            .check_method(&identity, "plugin.list", &json!({ "workspace_id": "w-00" }))
            .is_ok()
    );
    assert!(
        scope
            .check_method(&identity, "plugin.list", &json!({ "workspace_id": "w-01" }))
            .is_err()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "plugin.clone",
                &json!({ "workspace_id": "w-00", "plugin_id": "local.demo", "copy_data": true })
            )
            .is_ok()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "plugin.clone",
                &json!({ "workspace_id": "w-01", "plugin_id": "local.demo" })
            )
            .is_err()
    );
    assert!(
        scope
            .check_method(&identity, "settings.get", &json!({}))
            .is_err()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "plugin.runtime.list",
                &json!({ "workspace_id": "w-00" })
            )
            .is_ok()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "plugin.runtime.window.update",
                &json!({ "workspace_id": "w-00", "plugin_id": "local.demo" })
            )
            .is_ok()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "ui.open_devtools",
                &json!({ "window_label": "control" })
            )
            .is_err()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "ui.open_devtools",
                &json!({ "window_label": "workspace-w-00" })
            )
            .is_ok()
    );
    assert!(
        scope
            .check_method(&identity, "ui.get_language", &json!({}))
            .is_ok()
    );
    assert!(
        scope
            .check_method(&identity, "ui.set_labels", &json!({}))
            .is_ok()
    );
    assert!(
        scope
            .check_method(&identity, "ui.set_language", &json!({ "language": "en" }))
            .is_err()
    );
    Ok(())
}

// 覆盖：通知与确认浮窗只能操作自身 subject，跨 subject 与跨类型调用均被拒。
#[test]
fn dialog_scope_enforces_subject_and_method() -> anyhow::Result<()> {
    let notify_scope = HostScope::DialogNotify("n-1".to_string());
    let notify_identity = TokenIdentity::host_window(
        "notify-n-1".to_string(),
        WindowKind::DialogNotify,
        None,
        Some("n-1".to_string()),
    );
    assert!(
        notify_scope
            .check_method(
                &notify_identity,
                "dialog.notify_ack",
                &json!({ "notification_id": "n-1", "action": "click" })
            )
            .is_ok()
    );
    assert!(
        notify_scope
            .check_method(
                &notify_identity,
                "dialog.notify_ack",
                &json!({ "notification_id": "n-2", "action": "dismiss" })
            )
            .is_err()
    );
    assert!(
        notify_scope
            .check_method(&notify_identity, "workspace.list", &json!({}))
            .is_err()
    );
    // dialog 浮窗只能打开自身窗口的开发工具
    assert!(
        notify_scope
            .check_method(
                &notify_identity,
                "ui.open_devtools",
                &json!({ "window_label": "notify-n-1" })
            )
            .is_ok()
    );
    assert!(
        notify_scope
            .check_method(
                &notify_identity,
                "ui.open_devtools",
                &json!({ "window_label": "control" })
            )
            .is_err()
    );
    let confirm_scope = HostScope::DialogConfirm("n-2".to_string());
    let confirm_identity = TokenIdentity::host_window(
        "confirm-n-2".to_string(),
        WindowKind::DialogConfirm,
        None,
        Some("n-2".to_string()),
    );
    assert!(
        confirm_scope
            .check_method(
                &confirm_identity,
                "dialog.confirm_respond",
                &json!({ "request_id": "n-2", "confirmed": true })
            )
            .is_ok()
    );
    assert!(
        confirm_scope
            .check_method(
                &confirm_identity,
                "dialog.notify_ack",
                &json!({ "notification_id": "n-2", "action": "click" })
            )
            .is_err()
    );
    Ok(())
}

// 覆盖：故障弹窗只能处理自身故障编号，不能调用工作区或其他方法。
#[test]
fn fault_scope_enforces_fault_id_and_method() -> anyhow::Result<()> {
    let scope = HostScope::DialogFault("n-5".to_string());
    let identity = TokenIdentity::host_window(
        "fault-n-5".to_string(),
        WindowKind::DialogFault,
        None,
        Some("n-5".to_string()),
    );
    assert_eq!(
        HostScope::from_identity(&identity),
        Some(HostScope::DialogFault("n-5".to_string()))
    );
    assert!(
        scope
            .check_method(
                &identity,
                "dialog.fault_resolve",
                &json!({ "fault_id": "n-5", "action": "restart" })
            )
            .is_ok()
    );
    assert!(
        scope
            .check_method(
                &identity,
                "dialog.fault_resolve",
                &json!({ "fault_id": "n-6", "action": "restart" })
            )
            .is_err()
    );
    assert!(
        scope
            .check_method(&identity, "workspace.list", &json!({}))
            .is_err()
    );
    assert!(
        scope
            .check_method(&identity, "ui.get_language", &json!({}))
            .is_ok()
    );
    assert!(
        scope
            .check_method(&identity, "ui.set_language", &json!({ "language": "en" }))
            .is_err()
    );
    assert!(!scope.allows_event("plugins-changed", &json!({ "workspace_id": "w-00" })));
    Ok(())
}

// 覆盖：广播只投递给控制中心与匹配工作区的窗口，dialog 浮窗不接收宿主广播。
#[test]
fn event_filter_targets_matching_workspace_only() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_scope = HostScope::Workspace(workspace_id);
    let data = json!({ "workspace_id": "w-00" });
    assert!(workspace_scope.allows_event("plugins-changed", &data));
    assert!(!workspace_scope.allows_event("plugins-changed", &json!({ "workspace_id": "w-01" })));
    assert!(!workspace_scope.allows_event("workspaces-changed", &json!({})));
    assert!(!workspace_scope.allows_event("import-progress", &json!({})));
    assert!(HostScope::Control.allows_event("anything", &json!({})));
    assert!(!HostScope::DialogNotify("n-1".to_string()).allows_event("plugins-changed", &data));
    assert!(workspace_scope.allows_event("language-changed", &json!({ "language": "en" })));
    assert!(
        HostScope::DialogNotify("n-1".to_string())
            .allows_event("language-changed", &json!({ "language": "en" }))
    );
    assert!(
        HostScope::DialogFault("n-2".to_string())
            .allows_event("language-changed", &json!({ "language": "en" }))
    );
    assert!(
        HostScope::DialogConfirm("n-3".to_string())
            .allows_event("language-changed", &json!({ "language": "en" }))
    );
    Ok(())
}
