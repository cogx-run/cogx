//! 令牌与实例生命周期：插件实例登记/结束、宿主窗口令牌签发/吊销与授权快照同步。

use cogx_core::contract::AuthRecord;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::PresetId;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HostCapability;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use cogx_core::plugin_domain;
use cogx_core::time::now_unix_ms;

use super::ServerState;

/// 本地登记实例的返回信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredInstance {
    /// 插件域，同时是令牌表的辅助索引键。
    pub domain: String,
    /// 实例启动时间（Unix 毫秒）。
    pub started_at: i64,
    /// 本次代际的插件令牌。
    pub token: Token,
}

impl ServerState {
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
        let identity = TokenIdentity::plugin(
            workspace_id.clone(),
            source.clone(),
            plugin_name.clone(),
            mode,
            window_label,
        )
        .into_instance(started_at, auth);
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.issue(identity)?
        };
        Ok(RegisteredInstance {
            domain,
            started_at,
            token,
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
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let (token, entry) = tokens.find_by_domain(domain)?;
            let token_ok = match expected_token {
                Some(expected) => expected == &token,
                None => true,
            };
            let stage_ok = !require_loading
                || entry.state.unwrap_or(InstanceState::Loading) == InstanceState::Loading;
            if !token_ok || !stage_ok {
                return None;
            }
            entry
        };
        {
            let mut assets = match self.plugin_assets.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assets.remove(domain);
        }
        for connection in &removed.page_connections {
            {
                let mut bus = match self.bus.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                bus.remove_connection(*connection);
            }
            {
                let mut page_states = match self.page_states.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                page_states.remove(*connection);
            }
            {
                let mut connections = match self.connections.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                connections.remove(connection);
            }
        }
        // 数据与日志先落盘，令牌作为身份根基最后吊销。
        log_before_revoke(&removed);
        {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.remove_by_domain(domain);
        }
        // 定时器绑定页面连接，实例结束时按实例域兜底清理一次。
        if let Some(timers) = &self.timers {
            timers.clear_instance(domain);
        }
        self.clear_plugin_memory(domain);
        // 实例结束：挂起的确认统一按取消处理并通知窗口层关闭，同时清空限流窗口。
        if let (Some(workspace_id), Some(plugin_id)) =
            (removed.workspace_id.as_ref(), removed.plugin_id())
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
    pub(crate) fn reset_instance_keeping_token(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<TokenIdentity> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        let (_, removed) = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.find_by_domain(&domain)?
        };
        {
            let mut assets = match self.plugin_assets.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            assets.remove(&domain);
        }
        for connection in &removed.page_connections {
            {
                let mut bus = match self.bus.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                bus.remove_connection(*connection);
            }
            {
                let mut page_states = match self.page_states.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                page_states.remove(*connection);
            }
            {
                let mut connections = match self.connections.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                connections.remove(connection);
            }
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
    pub(crate) fn mark_token_ended(&self, token: &str) {
        let mut ended = match self.ended_tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        ended.insert(token.to_string());
    }

    /// 判断令牌是否属于已结束的插件实例。
    pub(crate) fn is_token_ended(&self, token: &str) -> bool {
        let ended = match self.ended_tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        ended.contains(token)
    }

    /// 查内存令牌表识别请求身份；令牌缺失或格式不对都返回 None。
    pub fn authenticate(&self, token_text: &str) -> Option<TokenIdentity> {
        let token = match Token::parse(token_text) {
            Ok(value) => value,
            Err(_) => return None,
        };
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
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
        let identity =
            TokenIdentity::host_window(window_label.to_string(), kind, workspace_id, subject_id);
        let mut stale_token: Option<Token> = None;
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some((existing_token, current)) = tokens.lookup_by_label(window_label) {
                let same_identity = current.window_kind == identity.window_kind
                    && current.workspace_id == identity.workspace_id
                    && current.subject_id == identity.subject_id;
                if same_identity {
                    return Ok(existing_token);
                }
                tokens.revoke(&existing_token);
                stale_token = Some(existing_token);
            }
            tokens.issue(identity)?
        };
        if stale_token.is_some() {
            self.cleanup_host_window_connections(window_label);
        }
        Ok(token)
    }

    /// 按窗口标签查宿主窗口令牌；不存在返回 None。
    pub fn host_window_token(&self, window_label: &str) -> Option<Token> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.token_for_label(window_label)
    }

    /// 按窗口标签查宿主窗口令牌与条目；页面路由注入引导数据前用于校验域归属。
    pub fn host_window_identity(&self, window_label: &str) -> Option<(Token, TokenIdentity)> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.lookup_by_label(window_label)
    }

    /// 确保程序坞能力令牌存在并处于寄生主窗形态（不注入）。
    pub fn ensure_dock_embedded_capability(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Token> {
        let label = cogx_core::address::workspace_label(workspace_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Dock,
            WindowKind::Dock,
            label,
            true,
        )
    }

    /// 确保程序坞能力令牌进入独立 dock.html 窗口形态并返回注入令牌。
    pub fn ensure_dock_window_token(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Token> {
        let label = cogx_core::address::dock_window_label(workspace_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Dock,
            WindowKind::Dock,
            label,
            false,
        )
    }

    /// 确保分屏预设能力令牌进入寄生主窗形态（不注入）。
    pub fn ensure_preset_embedded_capability(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<Token> {
        let label = cogx_core::address::workspace_label(workspace_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Preset(preset_id.clone()),
            WindowKind::Presets,
            label,
            true,
        )
    }

    /// 确保分屏预设能力令牌进入独立预设窗形态并返回注入令牌。
    pub fn ensure_preset_window_token(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<Token> {
        let label = cogx_core::address::preset_window_label(workspace_id, preset_id);
        self.ensure_capability(
            workspace_id,
            HostCapability::Preset(preset_id.clone()),
            WindowKind::Presets,
            label,
            false,
        )
    }

    // 按宿主能力写入或更新令牌条目；形态从独立窗口切回寄生时清理旧窗口连接。
    fn ensure_capability(
        &self,
        workspace_id: &WorkspaceId,
        capability: HostCapability,
        window_kind: WindowKind,
        window_label: String,
        embedded: bool,
    ) -> anyhow::Result<Token> {
        let identity = TokenIdentity::host_capability(
            capability.clone(),
            window_kind,
            Some(window_label),
            workspace_id.clone(),
            embedded,
        );
        let existing = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.find_capability(workspace_id, &capability)
        };
        if let Some((token, old_entry)) = existing {
            let old_label = old_entry.window_label.clone();
            let was_window = !old_entry.embedded;
            {
                let mut tokens = match self.tokens.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                tokens.update_entry(&token, |entry| {
                    *entry = identity;
                });
            }
            if embedded
                && was_window
                && let Some(label) = old_label
            {
                self.cleanup_host_window_connections(&label);
            }
            return Ok(token);
        }
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.issue(identity)?
        };
        Ok(token)
    }

    /// 撤销分屏预设能力令牌并清理其独立窗口连接；返回是否存在。
    pub fn revoke_preset_capability(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> bool {
        let found = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        let Some((token, entry)) = found else {
            return false;
        };
        {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.revoke(&token);
        }
        if !entry.embedded
            && let Some(label) = entry.window_label
        {
            self.cleanup_host_window_connections(&label);
        }
        true
    }

    /// 撤销工作区内全部宿主能力令牌（工作区关闭时清理）。
    pub fn revoke_workspace_capabilities(&self, workspace_id: &WorkspaceId) {
        let targets = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.capability_entries(workspace_id)
        };
        for (token, entry) in targets {
            {
                let mut tokens = match self.tokens.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                tokens.revoke(&token);
            }
            if !entry.embedded
                && let Some(label) = entry.window_label
            {
                self.cleanup_host_window_connections(&label);
            }
        }
    }

    /// 按承载窗口标签判断插件是否仍在该窗口，只有匹配时才终止实例（重启迁移时不误杀）。
    pub(crate) fn terminate_instance_if_in_window(&self, domain: &str, window_label: &str) {
        let matched = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match tokens.find_by_domain(domain) {
                Some((_, entry)) => entry.window_label.as_deref() == Some(window_label),
                None => false,
            }
        };
        if matched {
            self.terminate_instance(domain, None, false, |_| {});
        }
    }

    /// 吊销宿主窗口令牌并清理该窗口名下的宿主连接记录；窗口销毁时调用。
    pub fn revoke_host_window(&self, window_label: &str) -> Option<Token> {
        let token = {
            let mut tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let token = tokens.token_for_label(window_label)?;
            tokens.revoke(&token);
            token
        };
        self.cleanup_host_window_connections(window_label);
        Some(token)
    }

    // 清理指定窗口标签名下的宿主连接；令牌已在调用前吊销。
    fn cleanup_host_window_connections(&self, window_label: &str) {
        let connection_ids: Vec<PageConnectionId> = {
            let connections = match self.host_connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut ids: Vec<PageConnectionId> = Vec::new();
            for item in connections.values() {
                if item.window_label.as_deref() == Some(window_label) {
                    ids.push(item.connection_id);
                }
            }
            ids
        };
        for connection_id in connection_ids {
            self.cleanup_connection(connection_id);
        }
    }

    /// 指定工作区是否仍有存活的宿主窗口令牌（工作区主窗或分屏预设窗）。
    pub(crate) fn has_live_workspace_windows(&self, workspace_id: &WorkspaceId) -> bool {
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for entry in table.all_entries() {
            if !entry.is_host_window() {
                continue;
            }
            let is_workspace_window = matches!(
                entry.window_kind,
                Some(WindowKind::Workspace | WindowKind::Dock | WindowKind::Presets)
            );
            if is_workspace_window && entry.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 指定工作区是否还有运行中的插件实例（含 Dock 与 Solo）。
    pub(crate) fn has_running_instances(&self, workspace_id: &WorkspaceId) -> bool {
        let table = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for entry in table.plugin_instances() {
            if entry.workspace_id.as_ref() == Some(workspace_id) {
                return true;
            }
        }
        false
    }

    /// 把最新授权记录同步到运行中插件的令牌项；插件未运行时返回 false。
    pub fn update_plugin_auth(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        auth: AuthRecord,
    ) -> bool {
        let mut tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.update_auth(workspace_id, plugin_id, auth)
    }

    /// 是否接入了真实 Tauri 窗口层；自动卸载工作区只在有窗口层时启用。
    pub(crate) fn has_tauri_window_layer(&self) -> bool {
        self.app_handle.is_some()
    }
}
