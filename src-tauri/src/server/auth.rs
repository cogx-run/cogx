use std::sync::Arc;

use axum::extract::Request;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::HOST;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;
use cogx_core::contract::PluginName;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::identity::TokenIdentity;

use crate::state::ServerState;

/// Host 校验后的路由归属。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRoute {
    /// 宿主域 `cogx.localhost`。
    Host,
    /// 插件域 `<插件名>.<来源>.<短ID>.localhost`。
    Plugin {
        plugin_name: PluginName,
        source: SourceId,
        workspace_id: WorkspaceId,
        domain: String,
    },
}

/// 按标签逐段校验 Host，只接受两种精确形态；端口若出现必须与实际监听端口一致。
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

/// 所有请求先过 Host 校验；不合法一律 400，通过后把路由写入请求扩展。
pub async fn host_guard(
    State(state): State<Arc<ServerState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let host_value = match request.headers().get(HOST) {
        Some(value) => match value.to_str() {
            Ok(text) => text.to_string(),
            Err(_) => return (StatusCode::BAD_REQUEST, "invalid host header").into_response(),
        },
        None => return (StatusCode::BAD_REQUEST, "missing host header").into_response(),
    };
    let route = match parse_host(&host_value, state.port) {
        Some(value) => value,
        None => return (StatusCode::BAD_REQUEST, "invalid host").into_response(),
    };
    request.extensions_mut().insert(route);
    next.run(request).await
}

/// 判断令牌身份是否属于宿主（宿主令牌没有工作区、来源与插件名）。
pub fn is_host_identity(identity: &TokenIdentity) -> bool {
    identity.is_host()
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HostRoute;
    use super::parse_host;

    // 覆盖：合法宿主域与四段插件域解析成功，Host 大小写不敏感。
    #[test]
    fn accepts_host_and_plugin_domains() -> anyhow::Result<()> {
        assert_eq!(
            parse_host("cogx.localhost:51234", 51234),
            Some(HostRoute::Host)
        );
        assert_eq!(parse_host("COGX.LOCALHOST", 51234), Some(HostRoute::Host));

        let route = parse_host("pet.local.w-00.localhost:51234", 51234);
        match route {
            Some(HostRoute::Plugin {
                plugin_name,
                source,
                workspace_id,
                domain,
            }) => {
                assert_eq!(plugin_name.as_str(), "pet");
                assert_eq!(source.as_str(), "local");
                assert_eq!(workspace_id.as_str(), "w-00");
                assert_eq!(domain, "pet.local.w-00.localhost");
            }
            other => return Err(anyhow::anyhow!("unexpected route: {other:?}")),
        }
        Ok(())
    }

    // 覆盖：未知域、多余标签、端口不匹配、尾点与未启用来源都被拒。
    #[test]
    fn rejects_unknown_extra_and_mismatched_hosts() {
        let rejected = [
            "",
            "evil.example:51234",
            "pet.local.w-00.extra.localhost:51234",
            "x.pet.local.w-00.localhost:51234",
            "pet.local.w-00.localhost.evil.com:51234",
            "pet.local.w-00.localhost:51235",
            "pet.local.w-00.localhost:",
            "pet.official.w-00.localhost:51234",
            "pet.local.w-00.localhost:51234:99",
            "cogx.localhost.:51234",
        ];
        for value in rejected {
            assert!(parse_host(value, 51234).is_none(), "should reject {value}");
        }
        // HTTP Host 大小写不敏感，统一小写后再逐段校验
        assert!(parse_host("PET.local.w-00.localhost:51234", 51234).is_some());
    }
}
