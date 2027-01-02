//! 宿主与插件域名解析：只认宿主域与插件域两种精确形态。

use crate::contract::PluginName;
use crate::contract::PluginNamespace;
use crate::contract::WorkspaceId;
use crate::identity::HOST_DOMAIN;

/// Host 校验后的路由归属。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRoute {
    /// 宿主域 `cogx.localhost`，服务全部宿主页面与宿主 API 端点。
    Host,
    /// 插件域 `<插件名>.<命名空间>.<短ID>.localhost`，命名空间为来源或开发者云身份。
    Plugin {
        /// 插件目录名。
        plugin_name: PluginName,
        /// 命名空间：来源标识或开发者云身份 `cog-<slug>`。
        namespace: PluginNamespace,
        /// 所属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 规范化后的完整域名（不含端口）。
        domain: String,
    },
}

/// 按标签逐段校验 Host，只接受宿主域与四段插件域；端口若出现必须与实际监听端口一致。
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
    if labels.len() != 4 || labels[3] != "localhost" {
        return None;
    }
    let plugin_name = match PluginName::parse(labels[0]) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let namespace = match PluginNamespace::parse(labels[1]) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let workspace_id = match WorkspaceId::parse(labels[2]) {
        Ok(value) => value,
        Err(_) => return None,
    };
    Some(HostRoute::Plugin {
        plugin_name,
        namespace,
        workspace_id,
        domain: hostname,
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
