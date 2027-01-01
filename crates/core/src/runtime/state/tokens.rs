//! 令牌与实例生命周期：插件实例登记/结束、宿主窗口令牌签发/吊销与授权快照同步。

use crate::contract::AuthRecord;
use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::PluginInstanceChangePayload;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::identity::Token;
use crate::identity::TokenIdentity;
use crate::identity::WindowKind;
use crate::plugin_domain;
use crate::time::now_unix_ms;
use serde_json::json;

use super::CoreRuntime;
use crate::lock_recover;

mod capabilities;

/// 本地登记实例的返回信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredInstance {
    /// 插件域，同时是令牌表的辅助索引键。
    pub domain: String,
    /// 实例启动时间（Unix 毫秒）。
    pub started_at: i64,
    /// 本次代际的插件令牌。
    pub token: Token,
    /// 本次启动代际编号。
    pub launch_id: u64,
}

impl CoreRuntime {
    /// 登记本地插件实例（仅测试辅助）：使用默认未授权记录。
    #[cfg(test)]
    pub fn register_local_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_name: &PluginName,
        mode: PluginMode,
        window_label: String,
    ) -> anyhow::Result<RegisteredInstance> {
        self.register_instance(
            workspace_id,
            &SourceId::local(),
            plugin_name,
            mode,
            window_label,
            AuthRecord::default(),
        )
    }

    /// 登记任意来源（本地或挂载源）的插件实例：令牌项写入身份、生命周期与授权快照。
    pub fn register_instance(
        &self,
        workspace_id: &WorkspaceId,
        source: &SourceId,
        plugin_name: &PluginName,
        mode: PluginMode,
        window_label: String,
        auth: AuthRecord,
    ) -> anyhow::Result<RegisteredInstance> {
        let domain = plugin_domain(plugin_name, source, workspace_id);
        let started_at = now_unix_ms();
        let launch_id = self.next_launch_id();
        let identity = TokenIdentity::plugin(
            workspace_id.clone(),
            source.clone(),
            plugin_name.clone(),
            mode,
            window_label,
            started_at,
            auth,
        );
        let token = {
            let mut tokens = lock_recover(&self.tokens);
            tokens.issue(identity)?
        };
        {
            let mut tokens = lock_recover(&self.tokens);
            tokens.update_entry(&token, |entry| {
                if let Some(plugin) = entry.as_plugin_mut() {
                    plugin.launch_id = launch_id;
                }
            });
        }
        Ok(RegisteredInstance {
            domain,
            started_at,
            token,
            launch_id,
        })
    }

    /// 统一的实例结束清理：先清运行时状态并落盘日志，最后吊销令牌项。
    ///
    /// `expected_token` 为 Some 时只有当前域实例仍是该令牌代际才结束；
    /// `require_loading` 为 true 时只在实例仍是 loading 阶段才结束。
    pub fn terminate_instance<F>(
        &self,
        domain: &str,
        expected_token: Option<&Token>,
        require_loading: bool,
        log_before_revoke: F,
    ) -> Option<TokenIdentity>
    where
        F: FnOnce(&TokenIdentity),
    {
        let removed = {
            let tokens = lock_recover(&self.tokens);
            let (token, entry) = tokens.find_by_domain(domain)?;
            let token_ok = match expected_token {
                Some(expected) => expected == &token,
                None => true,
            };
            let stage_ok = !require_loading
                || entry.state().unwrap_or(InstanceState::Loading) == InstanceState::Loading;
            if !token_ok || !stage_ok {
                return None;
            }
            entry
        };
        {
            let mut assets = self.plugin_resources.assets_mut();
            assets.remove(domain);
        }
        for connection in removed.page_connections() {
            self.connections.remove_runtime(*connection);
        }
        // 数据与日志先落盘，令牌作为身份根基最后吊销。
        log_before_revoke(&removed);
        if let Some(window) = removed.solo_window() {
            self.window_port.persist_solo_state(window);
        }
        {
            let mut tokens = lock_recover(&self.tokens);
            tokens.remove_by_domain(domain);
        }
        // 定时器绑定页面连接，实例结束时按实例域兜底清理一次。
        if let Some(timers) = &self.timers {
            timers.clear_instance(domain);
        }
        self.clear_plugin_memory(domain);
        // 实例结束：挂起的确认统一按取消处理并通知窗口层关闭，同时清空限流窗口。
        if let (Some(workspace_id), Some(plugin_id)) = (removed.workspace_id(), removed.plugin_id())
        {
            self.cancel_confirms_for_instance(workspace_id, &plugin_id);
            self.clear_rate_limits(workspace_id, &plugin_id);
            self.release_fetch_limit(workspace_id, &plugin_id);
            // 最后一个实例结束后，若工作区已无归属窗口则自动卸载运行时。
            self.unload_workspace_if_idle(workspace_id);
        }
        Some(removed)
    }

    /// 结束插件实例的展示面与连接但保留令牌条目，供原地重启使用；返回旧条目。
    pub fn reset_instance_keeping_token(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<TokenIdentity> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        let (_, removed) = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_by_domain(&domain)?
        };
        {
            let mut assets = self.plugin_resources.assets_mut();
            assets.remove(&domain);
        }
        for connection in removed.page_connections() {
            self.connections.remove_runtime(*connection);
        }
        if let Some(timers) = &self.timers {
            timers.clear_instance(&domain);
        }
        self.clear_plugin_memory(&domain);
        self.cancel_confirms_for_instance(workspace_id, plugin_id);
        self.clear_rate_limits(workspace_id, plugin_id);
        self.release_fetch_limit(workspace_id, plugin_id);
        Some(removed)
    }

    /// 记下已结束实例的令牌，后续携带它的请求统一回 NOT_FOUND。
    pub fn mark_token_ended(&self, token: &str) {
        let mut table = lock_recover(&self.tokens);
        table.mark_ended(token);
    }

    /// 判断令牌是否属于已结束的插件实例。
    pub fn is_token_ended(&self, token: &str) -> bool {
        let table = lock_recover(&self.tokens);
        table.is_ended(token)
    }

    /// 查内存令牌表识别请求身份；令牌缺失或格式不对都返回 None。
    pub fn authenticate(&self, token_text: &str) -> Option<TokenIdentity> {
        let token = match Token::parse(token_text) {
            Ok(value) => value,
            Err(_) => return None,
        };
        let table = lock_recover(&self.tokens);
        table.lookup(&token)
    }

    /// 为宿主窗口签发令牌：同标签且身份一致时直接复用，身份不一致时吊销旧令牌后重新签发。
    ///
    /// 窗口销毁时由 `revoke_host_window` 按标签吊销；这里保证同一窗口标签永远只对应一个有效令牌。
    pub fn ensure_host_window_token(
        &self,
        window_label: &str,
        kind: WindowKind,
        workspace_id: Option<WorkspaceId>,
        subject_id: Option<String>,
    ) -> anyhow::Result<Token> {
        let opening_workspace = if kind == WindowKind::Workspace {
            workspace_id.clone()
        } else {
            None
        };
        let identity =
            TokenIdentity::host_window(window_label.to_string(), kind, workspace_id, subject_id);
        let mut stale_token: Option<Token> = None;
        let token = {
            let mut tokens = lock_recover(&self.tokens);
            let existing = tokens.lookup_by_label(window_label);
            match existing {
                Some((existing_token, current))
                    if current.window_kind() == identity.window_kind()
                        && current.workspace_id() == identity.workspace_id()
                        && current.subject_id() == identity.subject_id() =>
                {
                    existing_token
                }
                Some((existing_token, _)) => {
                    tokens.revoke(&existing_token);
                    stale_token = Some(existing_token);
                    tokens.issue(identity)?
                }
                None => tokens.issue(identity)?,
            }
        };
        if let Some(workspace_id) = &opening_workspace {
            self.workspace.clear_window_phase(workspace_id);
        }
        if stale_token.is_some() {
            self.cleanup_host_window_connections(window_label);
        }
        Ok(token)
    }

    /// 按窗口标签查宿主窗口令牌；不存在返回 None。
    pub fn host_window_token(&self, window_label: &str) -> Option<Token> {
        let tokens = lock_recover(&self.tokens);
        tokens.token_for_label(window_label)
    }

    /// 按窗口标签查宿主窗口令牌与条目；页面路由注入引导数据前用于校验域归属。
    pub fn host_window_identity(&self, window_label: &str) -> Option<(Token, TokenIdentity)> {
        let tokens = lock_recover(&self.tokens);
        tokens.lookup_by_label(window_label)
    }

    /// 按 Solo/Weblet 插件窗口标签查令牌与条目；IPC 不信任页面参数，只认 WebView 标签。
    pub fn plugin_window_identity(&self, window_label: &str) -> Option<(Token, TokenIdentity)> {
        let tokens = lock_recover(&self.tokens);
        tokens.lookup_plugin_by_label(window_label)
    }

    /// 按 Weblet 窗口标签取声明的站点 URL；供 IPC 校验调用页面与声明站点同源。
    ///
    /// 非 Weblet 窗口或资源快照缺失时返回 None。
    pub fn plugin_weblet_url(&self, window_label: &str) -> Option<String> {
        let (_, identity) = self.plugin_window_identity(window_label)?;
        let domain = identity.domain()?;
        let asset = self.plugin_asset(&domain)?;
        asset.meta.weblet.map(|weblet| weblet.url)
    }

    /// 标记插件实例就绪（loading → ready）；返回启动时间与是否发生状态切换。
    ///
    /// 状态切换在 Core 线程内完成，适配层只消费结果，不直接接触令牌表锁。
    pub fn mark_instance_ready(
        &self,
        domain: &str,
    ) -> anyhow::Result<crate::identity::MarkReadyOutcome> {
        let mut tokens = lock_recover(&self.tokens);
        tokens.mark_ready(domain)
    }

    /// 记录启动阶段的页面首次就绪：返回实例启动时间与是否首次记录；实例不存在时报 NOT_FOUND。
    pub fn mark_page_ready(&self, domain: &str) -> anyhow::Result<(i64, bool)> {
        let mut tokens = lock_recover(&self.tokens);
        let started_at = match tokens.lookup_by_domain(domain) {
            Some(instance) => instance.started_at().unwrap_or_else(now_unix_ms),
            None => return Err(crate::CogxError::not_found("instance not found").into()),
        };
        let first = tokens.mark_page_ready(domain)?;
        Ok((started_at, first))
    }

    /// 读取运行中插件的内存授权快照；插件未运行返回 None，调用方回退磁盘。
    pub fn plugin_auth_snapshot(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<AuthRecord> {
        let tokens = lock_recover(&self.tokens);
        tokens
            .find_plugin(workspace_id, plugin_id)
            .and_then(|(_, entry)| entry.auth().cloned())
    }

    /// 读取运行中插件的内存配置快照；插件未运行返回 None，调用方回退磁盘。
    pub fn plugin_config_snapshot(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<PluginConfig> {
        let tokens = lock_recover(&self.tokens);
        tokens
            .find_plugin(workspace_id, plugin_id)
            .and_then(|(_, entry)| entry.config().cloned())
    }

    /// 判断指定插件实例当前是否在运行。
    pub fn has_plugin_instance(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) -> bool {
        let tokens = lock_recover(&self.tokens);
        tokens.find_plugin(workspace_id, plugin_id).is_some()
    }

    /// 读取指定运行中插件的全部页面连接编号。
    pub fn plugin_page_connections(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Vec<PageConnectionId> {
        let tokens = lock_recover(&self.tokens);
        match tokens.find_plugin(workspace_id, plugin_id) {
            Some((_, identity)) => identity.page_connections().to_vec(),
            None => Vec::new(),
        }
    }

    /// 按插件域读取运行实例的全部页面连接编号。
    pub fn plugin_page_connections_by_domain(&self, domain: &str) -> Vec<PageConnectionId> {
        let tokens = lock_recover(&self.tokens);
        match tokens.lookup_by_domain(domain) {
            Some(instance) => instance.page_connections().to_vec(),
            None => Vec::new(),
        }
    }

    /// 读取全部运行中插件的页面连接编号。
    pub fn all_plugin_page_connections(&self) -> Vec<PageConnectionId> {
        let tokens = lock_recover(&self.tokens);
        let mut list: Vec<PageConnectionId> = Vec::new();
        for entry in tokens.plugin_instances() {
            for connection in entry.page_connections() {
                list.push(*connection);
            }
        }
        list
    }

    /// 写入磁盘成功后同步运行中插件的配置快照；未运行时只落盘。
    pub fn update_plugin_config(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        config: PluginConfig,
    ) -> bool {
        let mut tokens = lock_recover(&self.tokens);
        tokens.update_config(workspace_id, plugin_id, config)
    }

    /// 窗口关闭时仅在当前实例代际与窗口一致时终止；过期窗口事件直接忽略。
    ///
    /// 返回是否实际终止了实例，供窗口销毁后决定是否广播刷新。
    pub fn terminate_instance_if_launch(&self, domain: &str, launch_id: u64) -> bool {
        let matched = {
            let tokens = lock_recover(&self.tokens);
            match tokens.find_by_domain(domain) {
                Some((_, entry)) => entry.launch_id() == Some(launch_id),
                None => false,
            }
        };
        if matched {
            self.terminate_instance(domain, None, false, |_| {})
                .is_some()
        } else {
            false
        }
    }

    /// 吊销宿主窗口令牌并清理该窗口名下的宿主连接记录；窗口销毁时调用。
    ///
    /// 文件预览与详情窗口关闭后若工作区主窗也已关闭，顺带检查工作区是否已空闲可卸载。
    pub fn revoke_host_window(&self, window_label: &str) -> Option<Token> {
        let (token, opening_workspace, auxiliary_workspace) = {
            let mut tokens = lock_recover(&self.tokens);
            let token = tokens.token_for_label(window_label)?;
            let entry = tokens.lookup(&token);
            let opening_workspace = entry
                .as_ref()
                .filter(|entry| entry.window_kind() == WindowKind::Workspace)
                .and_then(|entry| entry.workspace_id().cloned());
            let auxiliary_workspace = entry
                .as_ref()
                .filter(|entry| {
                    matches!(
                        entry.window_kind(),
                        WindowKind::FilePreview | WindowKind::Detail
                    )
                })
                .and_then(|entry| entry.workspace_id().cloned());
            tokens.revoke(&token);
            (token, opening_workspace, auxiliary_workspace)
        };
        if let Some(workspace_id) = opening_workspace {
            self.workspace.clear_window_phase(&workspace_id);
        }
        self.cleanup_host_window_connections(window_label);
        if let Some(workspace_id) = auxiliary_workspace
            && !self.has_live_workspace_main_window(&workspace_id)
        {
            self.unload_workspace_if_idle(&workspace_id);
        }
        Some(token)
    }

    // 清理指定窗口标签名下的宿主连接；令牌已在调用前吊销。
    fn cleanup_host_window_connections(&self, window_label: &str) {
        let connection_ids: Vec<PageConnectionId> =
            self.connections.host_connections_for_window(window_label);
        for connection_id in connection_ids {
            self.cleanup_connection(connection_id);
        }
    }

    /// 把最新授权记录同步到运行中插件的令牌项；插件未运行时返回 false。
    pub fn update_plugin_auth(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        auth: AuthRecord,
    ) -> bool {
        let updated = {
            let mut tokens = lock_recover(&self.tokens);
            tokens.update_auth(workspace_id, plugin_id, auth.clone())
        };
        if updated {
            let payload = serde_json::to_value(PluginInstanceChangePayload::auth(auth))
                .unwrap_or_else(|_| json!({}));
            self.push_plugin_event_to_instance(workspace_id, plugin_id, "instance-change", payload);
        }
        updated
    }
}
