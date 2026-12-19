//! 宿主与插件域名解析：按标签逐段校验 Host，归入四种精确形态。
//!
//! 规则放在核心层，HTTP 适配层只负责取出 Host 头、调用解析并分派。

use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::identity::DIALOG_DOMAIN;
use crate::identity::HOST_DOMAIN;

/// Host 校验后的路由归属。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRoute {
    /// 控制中心域 `cogx.localhost`，只服务控制中心页面。
    Control,
    /// 通知/确认浮窗域 `dialog.cogx.localhost`，归属控制中心。
    Dialog,
    /// 工作区宿主域 `<短ID>.localhost`，服务工作区主窗。
    WorkspaceHost {
        /// 短 ID 对应的已登记工作区格式标识。
        workspace_id: WorkspaceId,
        /// 规范化后的完整域名（不含端口）。
        domain: String,
    },
    /// 独立 Dock 窗口域 `dock.<短ID>.localhost`，只服务 `dock.html`。
    DockHost {
        /// 窗口归属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 规范化后的完整域名（不含端口）。
        domain: String,
    },
    /// 独立分屏预设窗域 `<p-xx>.<短ID>.localhost`，只服务 `presets.html`。
    PresetHost {
        /// 预设短 ID。
        preset_id: PresetId,
        /// 所属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 规范化后的完整域名（不含端口）。
        domain: String,
    },
    /// 插件域 `<插件名>.<来源>.<短ID>.localhost`。
    Plugin {
        /// 插件目录名。
        plugin_name: PluginName,
        /// 插件来源标识。
        source: SourceId,
        /// 所属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 规范化后的完整域名（不含端口）。
        domain: String,
    },
}

/// 按标签逐段校验 Host，只接受四种精确形态；端口若出现必须与实际监听端口一致。
///
/// 解析步骤：先统一小写并剥离端口，再依次匹配控制中心域、dialog 子域、
/// 两段工作区域和四段插件域；其余形态一律返回 `None`。
pub fn parse_host(host_value: &str, port: u16) -> Option<HostRoute> {
    let trimmed = host_value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lowered = trimmed.to_ascii_lowercase();
    let hostname = match lowered.split_once(':') {
        Some((name, port_text)) => {
            if port_text.is_empty() || port_text.contains(':') {
                return None;
            }
            let parsed = match port_text.parse::<u16>() {
                Ok(value) => value,
                Err(_) => return None,
            };
            if parsed != port {
                return None;
            }
            name.to_string()
        }
        None => lowered.clone(),
    };
    if hostname == HOST_DOMAIN {
        return Some(HostRoute::Control);
    }
    if hostname == DIALOG_DOMAIN {
        return Some(HostRoute::Dialog);
    }
    let labels: Vec<&str> = hostname.split('.').collect();
    if labels.len() == 2 && labels[1] == "localhost" {
        let workspace_id = match WorkspaceId::parse(labels[0]) {
            Ok(value) => value,
            Err(_) => return None,
        };
        return Some(HostRoute::WorkspaceHost {
            workspace_id,
            domain: hostname,
        });
    }
    if labels.len() == 3 && labels[2] == "localhost" {
        let workspace_id = match WorkspaceId::parse(labels[1]) {
            Ok(value) => value,
            Err(_) => return None,
        };
        if labels[0] == "dock" {
            return Some(HostRoute::DockHost {
                workspace_id,
                domain: hostname,
            });
        }
        let preset_id = match PresetId::parse(labels[0]) {
            Ok(value) => value,
            Err(_) => return None,
        };
        return Some(HostRoute::PresetHost {
            preset_id,
            workspace_id,
            domain: hostname,
        });
    }
    if labels.len() != 4 {
        return None;
    }
    if labels[3] != "localhost" {
        return None;
    }
    let plugin_name = match PluginName::parse(labels[0]) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let source = match SourceId::parse(labels[1]) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let workspace_id = match WorkspaceId::parse(labels[2]) {
        Ok(value) => value,
        Err(_) => return None,
    };
    Some(HostRoute::Plugin {
        plugin_name,
        source,
        workspace_id,
        domain: hostname,
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
