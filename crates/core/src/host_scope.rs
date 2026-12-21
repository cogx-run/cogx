//! 宿主 API 作用域规则：按窗口令牌限制可调用方法，并决定广播投递范围。
//!
//! 规则只依赖令牌身份与 JSON 参数，与传输层无关，放在核心层统一维护。

use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::identity::TokenIdentity;
use crate::identity::WindowKind;
use serde_json::Value;

/// 宿主窗口令牌的 API 与广播作用域。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostScope {
    /// 控制中心窗口：全量宿主 API 与全部广播。
    Control,
    /// 工作区窗口：仅本工作区的插件、授权、数据、回收站与导入。
    Workspace(WorkspaceId),
    /// 通知卡窗：仅自身通知的点击与消失回调。
    DialogNotify(String),
    /// 确认浮窗：仅自身确认请求的应答回调。
    DialogConfirm(String),
    /// 故障弹窗：仅自身故障编号的处理动作。
    DialogFault(String),
    /// 授权提示窗：仅定位所属工作区插件的授权页面并关闭自身。
    DialogAuth {
        workspace_id: WorkspaceId,
        plugin_id: String,
    },
}

impl HostScope {
    /// 从令牌身份推导作用域；字段不完整、寄生能力令牌或插件承载令牌返回 None。
    pub fn from_identity(identity: &TokenIdentity) -> Option<Self> {
        if identity.embedded {
            return None;
        }
        let kind = identity.window_kind?;
        match kind {
            WindowKind::Control => Some(Self::Control),
            WindowKind::Workspace | WindowKind::Dock | WindowKind::Presets => {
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
            WindowKind::DialogFault => {
                let subject_id = identity.subject_id.clone()?;
                Some(Self::DialogFault(subject_id))
            }
            WindowKind::DialogAuth => {
                let workspace_id = identity.workspace_id.clone()?;
                let plugin_id = identity.subject_id.clone()?;
                Some(Self::DialogAuth {
                    workspace_id,
                    plugin_id,
                })
            }
            WindowKind::Solo | WindowKind::DockPlugin => None,
        }
    }

    /// 校验一次宿主 API 调用是否落在作用域内；跨窗口回调、跨工作区访问一律拒绝。
    pub fn check_method(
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
            Self::DialogFault(subject_id) => check_dialog_fault(subject_id, method, params)?,
            Self::DialogAuth {
                workspace_id,
                plugin_id,
            } => check_dialog_auth(workspace_id, plugin_id, method, params)?,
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
    pub fn allows_event(&self, event: &str, data: &Value) -> bool {
        if event == "language-changed" {
            return true;
        }
        match self {
            Self::Control => true,
            Self::Workspace(workspace_id) => {
                if event == "import-progress" {
                    return true;
                }
                if !matches!(
                    event,
                    "plugins-changed"
                        | "workspaces-changed"
                        | "permissions-changed"
                        | "presets-changed"
                        | "dock-changed"
                        | "preset-focus"
                ) {
                    return false;
                }
                data.get("workspace_id").and_then(Value::as_str) == Some(workspace_id.as_str())
            }
            Self::DialogNotify(_)
            | Self::DialogConfirm(_)
            | Self::DialogFault(_)
            | Self::DialogAuth { .. } => false,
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
            | "plugin.set_navbar"
            | "plugin.open"
            | "plugin.close"
            | "plugin.clone"
            | "plugin.running_list"
            | "plugin.set_window_appearance"
            | "plugin.switch_mode"
            | "plugin.center_window"
            | "plugin.set_window_devtools"
            | "plugin.prepare_staging"
            | "plugin.import_staging"
            | "plugin.import_clipboard"
            | "backup.list"
            | "backup.restore"
            | "backup.cleanup"
            | "preset.list"
            | "preset.save"
            | "preset.delete"
            | "preset.open"
            | "preset.reopen_slot"
            | "dock.get"
            | "dock.save"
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
            | "dialog.native_alert"
            | "language.get"
            | "ui.set_labels"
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
            | "dialog.native_alert"
            | "language.get"
            | "ui.set_labels"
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
        "language.get" | "ui.set_labels" | "internal.open_devtools" | "dialog.native_alert" => {
            Ok(())
        }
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
        "language.get" | "ui.set_labels" | "internal.open_devtools" | "dialog.native_alert" => {
            Ok(())
        }
        _ => Err(permission_denied(format!(
            "method is not allowed for confirm dialog: {method}"
        ))),
    }
}

// 故障弹窗只允许处理自身故障编号。
fn check_dialog_fault(subject_id: &str, method: &str, params: &Value) -> anyhow::Result<()> {
    match method {
        "fault.resolve" => {
            if params.get("fault_id").and_then(Value::as_str) == Some(subject_id) {
                Ok(())
            } else {
                Err(permission_denied(
                    "fault_id does not match the dialog window",
                ))
            }
        }
        "language.get" | "ui.set_labels" | "internal.open_devtools" | "dialog.native_alert" => {
            Ok(())
        }
        _ => Err(permission_denied(format!(
            "method is not allowed for fault dialog: {method}"
        ))),
    }
}

// 授权提示窗只允许申请定位所属插件的授权页或关闭自身。
fn check_dialog_auth(
    workspace_id: &WorkspaceId,
    plugin_id: &str,
    method: &str,
    params: &Value,
) -> anyhow::Result<()> {
    match method {
        "permission.open_center" => {
            let workspace_ok =
                params.get("workspace_id").and_then(Value::as_str) == Some(workspace_id.as_str());
            let plugin_ok = params.get("plugin_id").and_then(Value::as_str) == Some(plugin_id);
            if workspace_ok && plugin_ok {
                Ok(())
            } else {
                Err(permission_denied(
                    "permission.open_center target does not match the auth dialog",
                ))
            }
        }
        "auth.dismiss"
        | "language.get"
        | "ui.set_labels"
        | "internal.open_devtools"
        | "dialog.native_alert" => Ok(()),
        _ => Err(permission_denied(format!(
            "method is not allowed for auth dialog: {method}"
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
mod tests;
