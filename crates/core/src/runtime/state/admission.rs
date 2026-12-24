//! 请求准入：一次 Core 往返完成令牌认证、页面连接登记与插件方法限流判定。
//!
//! Web 服务层分发入口只需调用 `admit_request`，不必把认证、连接挂接与限流拆成多次队列往返。

use crate::contract::PageConnectionId;
use crate::contract::plugin_method;
use crate::identity::TokenIdentity;
use crate::rate_limit::RateDecision;

use super::CoreRuntime;

/// 请求准入结果：身份有效时带上连接挂接结果与可选的限流判定。
pub enum RequestAdmission {
    /// 令牌有效，页面连接已挂到对应身份；`rate_decision` 仅插件限流方法有值。
    Authenticated {
        identity: TokenIdentity,
        rate_decision: Option<RateDecision>,
    },
    /// 令牌属于已通过 `plugin.exit` 结束的实例。
    Ended,
    /// 令牌缺失或无效。
    Denied,
}

impl CoreRuntime {
    /// 认证请求令牌、登记页面连接并按方法注册表执行插件限流判定。
    ///
    /// 宿主窗口令牌登记到宿主连接表；插件令牌把连接挂到实例的页面连接集合；
    /// 公开插件方法若在注册表里配置了限流，会在此处推进窗口计数并记录聚合日志。
    pub fn admit_request(
        &self,
        token_text: &str,
        connection_id: PageConnectionId,
        method: &str,
    ) -> RequestAdmission {
        let Some(identity) = self.authenticate(token_text) else {
            if self.is_token_ended(token_text) {
                return RequestAdmission::Ended;
            }
            return RequestAdmission::Denied;
        };
        if identity.is_host_window() {
            self.register_host_connection(connection_id, &identity);
            return RequestAdmission::Authenticated {
                identity,
                rate_decision: None,
            };
        }
        if let Some(domain) = identity.domain() {
            let mut tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.add_connection(&domain, connection_id);
        }
        let rate_decision = self.check_plugin_rate_limit(&identity, method);
        RequestAdmission::Authenticated {
            identity,
            rate_decision,
        }
    }

    // 按方法注册表做限流判定；未配置限流或身份字段不全时返回 None。
    fn check_plugin_rate_limit(
        &self,
        identity: &TokenIdentity,
        method: &str,
    ) -> Option<RateDecision> {
        let spec = plugin_method(method)?;
        let limit = spec.rate_limit?;
        let workspace_id = identity.workspace_id()?;
        let plugin_id = identity.plugin_id()?;
        let decision = self.check_rate_limit(workspace_id, &plugin_id, limit.key, limit.rule);
        if let RateDecision::RateLimited { first_in_window } = decision {
            self.log_rate_limited(
                workspace_id,
                &plugin_id,
                limit.key,
                limit.detail,
                first_in_window,
            );
            if limit.alert {
                self.emit_rate_limit_alert(workspace_id, &plugin_id, limit.key);
            }
        }
        Some(decision)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::RequestAdmission;
    use crate::contract::PageConnectionId;
    use crate::contract::PluginMode;
    use crate::contract::PluginName;
    use crate::contract::WorkspaceId;
    use crate::identity::WindowKind;
    use crate::rate_limit::RateDecision;
    use crate::runtime::state::tests::create_state;

    // 覆盖：无效令牌被拒；宿主令牌登记宿主连接；插件令牌挂接页面连接并按注册表限流。
    #[test]
    fn admits_tokens_attaches_connections_and_limits_rate() -> anyhow::Result<()> {
        let root = crate::test_support::create_temp_root("state-admission")?;
        let runtime = create_state(root.join("logs"))?;
        let denied = runtime.admit_request("not-a-token", PageConnectionId(1), "storage.read");
        assert!(matches!(denied, RequestAdmission::Denied));

        let host_token =
            runtime.ensure_host_window_token("control", WindowKind::Control, None, None)?;
        let admitted =
            runtime.admit_request(host_token.as_str(), PageConnectionId(2), "workspace.list");
        assert!(matches!(
            admitted,
            RequestAdmission::Authenticated {
                rate_decision: None,
                ..
            }
        ));
        assert!(runtime.connections().has_control());

        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_name = PluginName::parse("demo")?;
        let registered = runtime.register_local_instance(
            &workspace_id,
            &plugin_name,
            PluginMode::Dock,
            "workspace-w-00".to_string(),
        )?;
        let admitted = runtime.admit_request(
            registered.token.as_str(),
            PageConnectionId(3),
            "storage.read",
        );
        let RequestAdmission::Authenticated {
            identity,
            rate_decision,
        } = admitted
        else {
            panic!("plugin token should be admitted");
        };
        assert_eq!(identity.workspace_id().map(|id| id.as_str()), Some("w-00"));
        assert!(rate_decision.is_none());
        let attached = runtime
            .tokens()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .lookup_by_connection(PageConnectionId(3))
            .and_then(|entry| entry.plugin_id())
            .map(|id| id.as_str().to_string());
        assert_eq!(attached, Some("local.demo".to_string()));

        // notify 限流：首次放行，2 秒内重复调用合并。
        let first = runtime.admit_request(registered.token.as_str(), PageConnectionId(3), "notify");
        assert!(matches!(
            first,
            RequestAdmission::Authenticated {
                rate_decision: Some(RateDecision::Allow),
                ..
            }
        ));
        let second =
            runtime.admit_request(registered.token.as_str(), PageConnectionId(3), "notify");
        assert!(matches!(
            second,
            RequestAdmission::Authenticated {
                rate_decision: Some(RateDecision::Merge),
                ..
            }
        ));

        // 结束后的令牌返回 Ended，便于分发层区分 NOT_FOUND。
        let plugin_id = crate::contract::PluginId::from_parts(
            &crate::contract::SourceId::local(),
            &plugin_name,
        );
        runtime.terminate_plugin_instance(&workspace_id, &plugin_id);
        runtime.mark_token_ended(registered.token.as_str());
        let ended = runtime.admit_request(registered.token.as_str(), PageConnectionId(3), "notify");
        assert!(matches!(ended, RequestAdmission::Ended));
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
