//! 宿主 API 作用域规则：按窗口令牌限制可调用方法，并决定广播投递范围。
//!
//! 方法清单与作用域要求统一来自 `contract::host_api::HOST_METHODS`，这里只做通用校验，
//! 不再维护第二份硬编码方法表。

use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::contract::host_api::HostScopeKind;
use crate::contract::host_api::SubjectRule;
use crate::contract::host_api::WorkspaceRule;
use crate::contract::host_api::host_method_spec;
use crate::contract::host_event::HostEventAudience;
use crate::contract::host_event::host_event_spec;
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
            WindowKind::Control => Some(HostScope::Control),
            WindowKind::Workspace | WindowKind::Dock | WindowKind::Presets => {
                let workspace_id = identity.workspace_id.clone()?;
                Some(HostScope::Workspace(workspace_id))
            }
            WindowKind::DialogNotify => {
                let subject_id = identity.subject_id.clone()?;
                Some(HostScope::DialogNotify(subject_id))
            }
            WindowKind::DialogConfirm => {
                let subject_id = identity.subject_id.clone()?;
                Some(HostScope::DialogConfirm(subject_id))
            }
            WindowKind::DialogFault => {
                let subject_id = identity.subject_id.clone()?;
                Some(HostScope::DialogFault(subject_id))
            }
            WindowKind::DialogAuth => {
                let workspace_id = identity.workspace_id.clone()?;
                let plugin_id = identity.subject_id.clone()?;
                Some(HostScope::DialogAuth {
                    workspace_id,
                    plugin_id,
                })
            }
            WindowKind::Solo | WindowKind::DockPlugin => None,
        }
    }

    /// 校验一次宿主 API 调用是否落在作用域内；未登记方法、跨窗口回调、跨工作区访问一律拒绝。
    pub fn check_method(
        &self,
        identity: &TokenIdentity,
        method: &str,
        params: &Value,
    ) -> anyhow::Result<()> {
        let spec = host_method_spec(method).ok_or_else(|| {
            CogxError::new(
                ErrorCode::NotSupported,
                format!("method is not supported: {method}"),
            )
        })?;
        if matches!(self, HostScope::Control) {
            return Ok(());
        }
        let scope_allowed = match (self, spec.scope) {
            (_, HostScopeKind::ControlOnly) => false,
            (HostScope::Workspace(_), HostScopeKind::Workspace | HostScopeKind::AnyHost) => true,
            (HostScope::DialogNotify(_), HostScopeKind::DialogNotify | HostScopeKind::AnyHost) => {
                true
            }
            (
                HostScope::DialogConfirm(_),
                HostScopeKind::DialogConfirm | HostScopeKind::AnyHost,
            ) => true,
            (HostScope::DialogFault(_), HostScopeKind::DialogFault | HostScopeKind::AnyHost) => {
                true
            }
            (HostScope::DialogAuth { .. }, HostScopeKind::DialogAuth | HostScopeKind::AnyHost) => {
                true
            }
            _ => false,
        };
        if !scope_allowed {
            return Err(permission_denied(format!(
                "method is not allowed for this window scope: {method}"
            )));
        }
        check_workspace_param(self, spec.workspace, params)?;
        check_subject(self, spec.subject, identity, params)?;
        Ok(())
    }

    /// 判断一条宿主广播是否应投递给本作用域的连接。
    pub fn allows_event(&self, event: &str, data: &Value) -> bool {
        if matches!(self, HostScope::Control) {
            return true;
        }
        let Some(spec) = host_event_spec(event) else {
            return false;
        };
        match self {
            HostScope::Control => true,
            HostScope::Workspace(workspace_id) => {
                if spec.audience == HostEventAudience::ControlOnly {
                    return false;
                }
                if spec.audience == HostEventAudience::Global || !spec.workspace_scoped {
                    return true;
                }
                data.get("workspace_id").and_then(Value::as_str) == Some(workspace_id.as_str())
            }
            HostScope::DialogNotify(_)
            | HostScope::DialogConfirm(_)
            | HostScope::DialogFault(_)
            | HostScope::DialogAuth { .. } => spec.audience == HostEventAudience::Global,
        }
    }
}

// 校验 workspace_id 入参：工作区窗口只能操作自身工作区。
fn check_workspace_param(
    scope: &HostScope,
    rule: WorkspaceRule,
    params: &Value,
) -> anyhow::Result<()> {
    let HostScope::Workspace(workspace_id) = scope else {
        return Ok(());
    };
    let requested = params.get("workspace_id").and_then(Value::as_str);
    if rule == WorkspaceRule::Required && requested.is_none() {
        return Err(permission_denied("workspace_id is required"));
    }
    if rule == WorkspaceRule::None || requested.is_none() {
        return Ok(());
    }
    if requested != Some(workspace_id.as_str()) {
        return Err(permission_denied(
            "workspace_id does not match the window workspace",
        ));
    }
    Ok(())
}

// 校验弹窗主体字段：通知/确认/故障只能操作自身编号，授权提示窗只能定位自身目标。
fn check_subject(
    scope: &HostScope,
    rule: SubjectRule,
    identity: &TokenIdentity,
    params: &Value,
) -> anyhow::Result<()> {
    match rule {
        SubjectRule::None => Ok(()),
        SubjectRule::NotificationId => {
            let HostScope::DialogNotify(subject) = scope else {
                return Err(permission_denied(
                    "notification callback is not allowed for this window",
                ));
            };
            if params.get("notification_id").and_then(Value::as_str) == Some(subject.as_str()) {
                Ok(())
            } else {
                Err(permission_denied(
                    "notification_id does not match the dialog window",
                ))
            }
        }
        SubjectRule::ConfirmRequestId => {
            let HostScope::DialogConfirm(subject) = scope else {
                return Err(permission_denied(
                    "confirm callback is not allowed for this window",
                ));
            };
            if params.get("request_id").and_then(Value::as_str) == Some(subject.as_str()) {
                Ok(())
            } else {
                Err(permission_denied(
                    "request_id does not match the dialog window",
                ))
            }
        }
        SubjectRule::FaultId => {
            let HostScope::DialogFault(subject) = scope else {
                return Err(permission_denied(
                    "fault callback is not allowed for this window",
                ));
            };
            if params.get("fault_id").and_then(Value::as_str) == Some(subject.as_str()) {
                Ok(())
            } else {
                Err(permission_denied(
                    "fault_id does not match the dialog window",
                ))
            }
        }
        SubjectRule::AuthTarget => {
            let HostScope::DialogAuth {
                workspace_id,
                plugin_id,
            } = scope
            else {
                return Err(permission_denied(
                    "auth prompt action is not allowed for this window",
                ));
            };
            let workspace_ok =
                params.get("workspace_id").and_then(Value::as_str) == Some(workspace_id.as_str());
            let plugin_ok = params.get("plugin_id").and_then(Value::as_str) == Some(plugin_id);
            if workspace_ok && plugin_ok {
                Ok(())
            } else {
                Err(permission_denied(
                    "dialog.permission_open_center target does not match the auth dialog",
                ))
            }
        }
        SubjectRule::SelfWindowLabel => {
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
            Ok(())
        }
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
