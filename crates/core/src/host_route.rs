//! 宿主与插件域名解析：只认宿主域与插件域两种精确形态。

use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::identity::HOST_DOMAIN;

/// Host 校验后的路由归属。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRoute {
    /// 宿主域 `cogx.localhost`，服务全部宿主页面与宿主 API 端点。
    Host,
    /// 插件域 `<插件名>.<来源>.<短ID>.localhost`，壁纸镜像域额外带显示器段与 `mirror` 段。
    Plugin {
        /// 插件目录名。
        plugin_name: PluginName,
        /// 插件来源标识。
        source: SourceId,
        /// 所属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 规范化后的完整域名（不含端口）。
        domain: String,
        /// 是否为壁纸镜像域。
        mirror: bool,
    },
}

/// 按标签逐段校验 Host，只接受宿主域、四段插件域与六段镜像域；端口若出现必须与实际监听端口一致。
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
        return Some(HostRoute::Host);
    }
    let labels: Vec<&str> = hostname.split('.').collect();
    let mirror = match labels.len() {
        4 if labels[3] == "localhost" => false,
        6 if labels[4] == "mirror" && labels[5] == "localhost" => {
            if !crate::address::is_valid_display_id(labels[3]) {
                return None;
            }
            true
        }
        _ => return None,
    };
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
        mirror,
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
