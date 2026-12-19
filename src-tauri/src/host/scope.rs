//! 宿主 API 作用域：按令牌所在窗口限制可调用方法，并决定宿主广播是否投递到该连接。

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use serde_json::Value;

/// 宿主窗口令牌的 API 与广播作用域。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HostScope {
    /// 控制中心窗口：全量宿主 API 与全部广播。
    Control,
    /// 工作区窗口：仅本工作区的插件、授权、数据、回收站与导入。
    Workspace(WorkspaceId),
    /// 通知卡窗：仅自身通知的点击与消失回调。
    DialogNotify(String),
    /// 确认浮窗：仅自身确认请求的应答回调。
    DialogConfirm(String),
}

impl HostScope {
    /// 从令牌身份推导作用域；字段不完整或插件承载令牌返回 None。
    pub(crate) fn from_identity(identity: &TokenIdentity) -> Option<Self> {
        let kind = identity.window_kind?;
        match kind {
            WindowKind::Control => Some(Self::Control),
            WindowKind::Workspace | WindowKind::Presets => {
                let workspace_id = identity.workspace_id.clone()?;
                Some(Self::Workspace(workspace_id))
            }
            WindowKind::DialogNotify => {
                let subject_id = identity.subject_id.clone()?;
                Some(Self::DialogNotify(subject_id))
            }
            WindowKind::DialogConfirm => {
                let subject_id = identity.subject_id.clone()?;
                Some(Self::DialogConfirm(subject_id))
            }
            WindowKind::Solo | WindowKind::DockPlugin => None,
        }
    }

    /// 校验一次宿主 API 调用是否落在作用域内；跨窗口回调、跨工作区访问一律拒绝。
    pub(crate) fn check_method(
        &self,
        identity: &TokenIdentity,
        method: &str,
        params: &Value,
    ) -> anyhow::Result<()> {
        match self {
            Self::Control => return Ok(()),
            Self::Workspace(workspace_id) => check_workspace_method(workspace_id, method, params)?,
            Self::DialogNotify(subject_id) => check_dialog_notify(subject_id, method, params)?,
            Self::DialogConfirm(subject_id) => check_dialog_confirm(subject_id, method, params)?,
        }
        // 非控制中心窗口只允许打开自身窗口的开发人员工具。
        if method == "internal.open_devtools" {
            let requested = params
                .get("window_label")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty());
            if let Some(label) = requested
                && identity.window_label.as_deref() != Some(label)
            {
                return Err(permission_denied(
                    "window_label does not match the current window",
                ));
            }
        }
        Ok(())
    }

    /// 判断一条宿主广播是否应投递给本作用域的连接。
    pub(crate) fn allows_event(&self, event: &str, data: &Value) -> bool {
        match self {
            Self::Control => true,
            Self::Workspace(workspace_id) => {
                if event == "import-progress" {
                    return true;
                }
                if !matches!(
                    event,
                    "plugins-changed" | "workspaces-changed" | "permissions-changed"
                ) {
                    return false;
                }
                data.get("workspace_id").and_then(Value::as_str) == Some(workspace_id.as_str())
            }
            Self::DialogNotify(_) | Self::DialogConfirm(_) => false,
        }
    }
}

// 工作区窗口允许的方法表与 workspace_id 入参校验。
fn check_workspace_method(
    workspace_id: &WorkspaceId,
    method: &str,
    params: &Value,
) -> anyhow::Result<()> {
    let allowed = matches!(
        method,
        "workspace.list"
            | "workspace.open"
            | "workspace.data_report"
            | "workspace.residual_list"
            | "workspace.reset_config"
            | "workspace.delete_storage"
            | "workspace.clear_auth"
            | "workspace.residual_cleanup_all"
            | "plugin.list"
            | "plugin.set_favorite"
            | "plugin.set_enabled"
            | "plugin.set_auto_reload"
            | "plugin.open"
            | "plugin.close"
            | "plugin.prepare_staging"
            | "plugin.import_staging"
            | "plugin.import_clipboard"
            | "permission.get"
            | "permission.list_dirs"
            | "permission.set_network"
            | "permission.set_workspace"
            | "permission.set_quota"
            | "trash.list"
            | "trash.soft_delete"
            | "trash.restore"
            | "trash.purge"
            | "trash.empty"
            | "dialog.pick_directory"
            | "internal.open_devtools"
    );
    if !allowed {
        return Err(permission_denied(format!(
            "method is not allowed for workspace window: {method}"
        )));
    }
    let needs_workspace_id = !matches!(
        method,
        "workspace.list"
            | "plugin.prepare_staging"
            | "dialog.pick_directory"
            | "internal.open_devtools"
    );
    if needs_workspace_id {
        let requested = params.get("workspace_id").and_then(Value::as_str);
        if requested != Some(workspace_id.as_str()) {
            return Err(permission_denied(
                "workspace_id does not match the window workspace",
            ));
        }
    }
    Ok(())
}

// 通知卡窗只允许操作自身通知编号。
fn check_dialog_notify(subject_id: &str, method: &str, params: &Value) -> anyhow::Result<()> {
    match method {
        "notify.click" | "notify.dismiss" => {
            if params.get("notification_id").and_then(Value::as_str) == Some(subject_id) {
                Ok(())
            } else {
                Err(permission_denied(
                    "notification_id does not match the dialog window",
                ))
            }
        }
        "internal.open_devtools" => Ok(()),
        _ => Err(permission_denied(format!(
            "method is not allowed for notify dialog: {method}"
        ))),
    }
}

// 确认浮窗只允许应答自身请求编号。
fn check_dialog_confirm(subject_id: &str, method: &str, params: &Value) -> anyhow::Result<()> {
    match method {
        "confirm.respond" => {
            if params.get("request_id").and_then(Value::as_str) == Some(subject_id) {
                Ok(())
            } else {
                Err(permission_denied(
                    "request_id does not match the dialog window",
                ))
            }
        }
        "internal.open_devtools" => Ok(()),
        _ => Err(permission_denied(format!(
            "method is not allowed for confirm dialog: {method}"
        ))),
    }
}

// 作用域拒绝统一使用 PERMISSION_DENIED。
fn permission_denied(message: impl Into<String>) -> anyhow::Error {
    CogxError::new(ErrorCode::PermissionDenied, message).into()
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HostScope;
    use cogx_core::contract::PluginMode;
    use cogx_core::contract::PluginName;
    use cogx_core::contract::SourceId;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::TokenIdentity;
    use cogx_core::identity::WindowKind;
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
                .check_method(&identity, "settings.get", &json!({}))
                .is_err()
        );
        assert!(
            scope
                .check_method(
                    &identity,
                    "internal.open_devtools",
                    &json!({ "window_label": "control" })
                )
                .is_err()
        );
        assert!(
            scope
                .check_method(
                    &identity,
                    "internal.open_devtools",
                    &json!({ "window_label": "workspace-w-00" })
                )
                .is_ok()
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
                    "notify.click",
                    &json!({ "notification_id": "n-1" })
                )
                .is_ok()
        );
        assert!(
            notify_scope
                .check_method(
                    &notify_identity,
                    "notify.dismiss",
                    &json!({ "notification_id": "n-2" })
                )
                .is_err()
        );
        assert!(
            notify_scope
                .check_method(&notify_identity, "workspace.list", &json!({}))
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
                    "confirm.respond",
                    &json!({ "request_id": "n-2", "confirmed": true })
                )
                .is_ok()
        );
        assert!(
            confirm_scope
                .check_method(
                    &confirm_identity,
                    "notify.click",
                    &json!({ "notification_id": "n-2" })
                )
                .is_err()
        );
        Ok(())
    }

    // 覆盖：广播只投递给控制中心与匹配工作区的窗口，dialog 浮窗不接收宿主广播。
    #[test]
    fn event_filter_targets_matching_workspace_only() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let workspace_scope = HostScope::Workspace(workspace_id);
        let data = json!({ "workspace_id": "w-00" });
        assert!(workspace_scope.allows_event("plugins-changed", &data));
        assert!(
            !workspace_scope.allows_event("plugins-changed", &json!({ "workspace_id": "w-01" }))
        );
        assert!(!workspace_scope.allows_event("workspaces-changed", &json!({})));
        assert!(workspace_scope.allows_event("import-progress", &json!({})));
        assert!(HostScope::Control.allows_event("anything", &json!({})));
        assert!(!HostScope::DialogNotify("n-1".to_string()).allows_event("plugins-changed", &data));
        Ok(())
    }
}
