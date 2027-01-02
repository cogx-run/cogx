//! 内存令牌表实现：统一保存宿主窗口、插件实例与 Solo 窗口运行态。

use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::VecDeque;

use crate::contract::AuthRecord;
use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

use super::MarkReadyOutcome;
use super::SoloWindowRuntime;
use super::TOKEN_ISSUE_ATTEMPTS;
use super::Token;
use super::TokenIdentity;
use super::WindowKind;
use super::plugin_domain_for_namespace;

/// 已结束令牌的保留上限；超出后按先进先出淘汰，避免长驻进程无限增长。
const MAX_ENDED_TOKENS: usize = 1024;

/// 内存令牌表：以令牌为键，管理宿主窗口与插件实例的身份锚点、生命周期与运行期授权快照。
#[derive(Debug, Default)]
pub struct TokenTable {
    /// 令牌到统一条目的主表。
    entries: HashMap<Token, TokenIdentity>,
    /// 插件域到令牌的辅助索引。
    domain_index: HashMap<String, Token>,
    /// 宿主窗口标签到令牌的辅助索引。
    label_index: HashMap<String, Token>,
    /// Solo/Weblet 插件窗口标签到令牌的辅助索引，供 IPC 按 WebView 标签识别身份。
    plugin_label_index: HashMap<String, Token>,
    /// 已通过 `plugin.exit` 结束的令牌集合：后续请求按 NOT_FOUND 拒绝。
    ended_tokens: HashSet<String>,
    /// 已结束令牌的入队顺序，配合上限做先进先出淘汰。
    ended_order: VecDeque<String>,
}

impl TokenTable {
    /// 创建空令牌表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 生成新令牌并登记条目；插件域或宿主窗口标签已被占用时拒绝。
    pub fn issue(&mut self, identity: TokenIdentity) -> anyhow::Result<Token> {
        if identity.is_plugin() {
            let domain = identity.domain().ok_or_else(|| {
                CogxError::invalid_argument("plugin token identity is missing workspace or ids")
            })?;
            if self.domain_index.contains_key(&domain) {
                return Err(CogxError::invalid_argument(format!(
                    "instance domain already occupied: {domain}"
                ))
                .into());
            }
        }
        if identity.is_host_window()
            && let Some(label) = identity.window_label()
            && self.label_index.contains_key(label)
        {
            return Err(CogxError::invalid_argument(format!(
                "window label already has a token: {label}"
            ))
            .into());
        }
        if identity.is_plugin()
            && identity.window_kind() == WindowKind::Solo
            && let Some(label) = identity.window_label()
            && self.plugin_label_index.contains_key(label)
        {
            return Err(CogxError::invalid_argument(format!(
                "plugin window label already has a token: {label}"
            ))
            .into());
        }
        for _ in 0..TOKEN_ISSUE_ATTEMPTS {
            let token = Token::generate()?;
            if self.entries.contains_key(&token) {
                continue;
            }
            self.insert_indexes(&token, &identity);
            self.entries.insert(token.clone(), identity);
            return Ok(token);
        }
        Err(CogxError::internal("failed to issue unique token").into())
    }

    /// 按令牌查条目快照；查不到返回 None。
    pub fn lookup(&self, token: &Token) -> Option<TokenIdentity> {
        self.entries.get(token).cloned()
    }

    /// 按令牌查条目引用，供表内方法读取；不对外暴露。
    fn lookup_ref(&self, token: &Token) -> Option<&TokenIdentity> {
        self.entries.get(token)
    }

    /// 按宿主窗口标签查令牌。
    pub fn token_for_label(&self, label: &str) -> Option<Token> {
        self.label_index.get(label).cloned()
    }

    /// 按宿主窗口标签查令牌与条目快照。
    pub fn lookup_by_label(&self, label: &str) -> Option<(Token, TokenIdentity)> {
        let token = self.token_for_label(label)?;
        let entry = self.entries.get(&token)?.clone();
        Some((token, entry))
    }

    /// 按 Solo/Weblet 插件窗口标签查令牌与条目快照；仅匹配插件窗口索引。
    pub fn lookup_plugin_by_label(&self, label: &str) -> Option<(Token, TokenIdentity)> {
        let token = self.plugin_label_index.get(label)?;
        let entry = self.entries.get(token)?.clone();
        Some((token.clone(), entry))
    }

    /// 按插件域查令牌与条目快照。
    pub fn lookup_by_domain(&self, domain: &str) -> Option<TokenIdentity> {
        let token = self.domain_index.get(domain)?;
        self.entries.get(token).cloned()
    }

    /// 按插件域查令牌与条目快照（含令牌）。
    pub fn find_by_domain(&self, domain: &str) -> Option<(Token, TokenIdentity)> {
        let token = self.domain_index.get(domain)?;
        let entry = self.entries.get(token)?.clone();
        Some((token.clone(), entry))
    }

    /// 按工作区与插件标识定位令牌条目。
    pub fn find_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<(Token, TokenIdentity)> {
        let namespace = plugin_id.namespace().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain_for_namespace(&plugin_name, namespace.as_str(), workspace_id);
        self.find_by_domain(&domain)
    }

    /// 把页面连接挂到插件条目上；条目不存在时返回 false。
    pub fn add_connection(&mut self, domain: &str, connection_id: PageConnectionId) -> bool {
        let Some(token) = self.domain_index.get(domain).cloned() else {
            return false;
        };
        let Some(entry) = self
            .entries
            .get_mut(&token)
            .and_then(TokenIdentity::as_plugin_mut)
        else {
            return false;
        };
        if !entry.page_connections.contains(&connection_id) {
            entry.page_connections.push(connection_id);
        }
        true
    }

    /// 连接断开时从所有插件条目移除该连接。
    pub fn detach_connection(&mut self, connection_id: PageConnectionId) {
        for entry in self.entries.values_mut() {
            if let Some(plugin) = entry.as_plugin_mut() {
                plugin
                    .page_connections
                    .retain(|item| item != &connection_id);
            }
        }
    }

    /// 把插件实例从 loading 切到 ready；重复握手保持 ready。
    pub fn mark_ready(&mut self, domain: &str) -> anyhow::Result<MarkReadyOutcome> {
        let token = self
            .domain_index
            .get(domain)
            .cloned()
            .ok_or_else(|| CogxError::not_found(format!("instance not found: {domain}")))?;
        let entry = self
            .entries
            .get_mut(&token)
            .ok_or_else(|| CogxError::not_found(format!("instance not found: {domain}")))?;
        let was_loading = entry.state().unwrap_or(InstanceState::Loading) == InstanceState::Loading;
        entry.mark_ready()?;
        let started_at = entry.started_at().ok_or_else(|| {
            CogxError::internal("plugin instance is missing started_at timestamp")
        })?;
        Ok(MarkReadyOutcome {
            started_at,
            transitioned: was_loading,
        })
    }

    /// 记录启动阶段的 `page_ready`：首次调用返回 true，重复调用返回 false。
    pub fn mark_page_ready(&mut self, domain: &str) -> anyhow::Result<bool> {
        let token = self
            .domain_index
            .get(domain)
            .cloned()
            .ok_or_else(|| CogxError::not_found(format!("instance not found: {domain}")))?;
        let entry = self
            .entries
            .get_mut(&token)
            .and_then(TokenIdentity::as_plugin_mut)
            .ok_or_else(|| CogxError::not_found(format!("instance not found: {domain}")))?;
        if entry.page_ready_recorded {
            return Ok(false);
        }
        entry.page_ready_recorded = true;
        Ok(true)
    }

    /// 更新运行中插件的授权快照；插件未运行时返回 false。
    pub fn update_auth(
        &mut self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        auth: AuthRecord,
    ) -> bool {
        let Some((token, _)) = self.find_plugin(workspace_id, plugin_id) else {
            return false;
        };
        if let Some(entry) = self
            .entries
            .get_mut(&token)
            .and_then(TokenIdentity::as_plugin_mut)
        {
            entry.auth = auth;
            return true;
        }
        false
    }

    /// 更新运行中插件的配置快照；插件未运行时返回 false。
    pub fn update_config(
        &mut self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        config: PluginConfig,
    ) -> bool {
        let Some((token, _)) = self.find_plugin(workspace_id, plugin_id) else {
            return false;
        };
        if let Some(entry) = self
            .entries
            .get_mut(&token)
            .and_then(TokenIdentity::as_plugin_mut)
        {
            entry.config = Some(config);
            return true;
        }
        false
    }

    /// 按插件域移除条目并清理索引；返回令牌与条目快照。
    pub fn remove_by_domain(&mut self, domain: &str) -> Option<(Token, TokenIdentity)> {
        let token = self.domain_index.get(domain)?.clone();
        self.remove_indexes(&token);
        let entry = self.entries.remove(&token)?;
        Some((token, entry))
    }

    /// 原地替换令牌条目：插件形态切换只更新位置与生命周期元数据，不换令牌；不存在返回 false。
    pub fn update_identity(&mut self, token: &Token, identity: TokenIdentity) -> bool {
        if !self.entries.contains_key(token) {
            return false;
        }
        self.remove_indexes(token);
        self.insert_indexes(token, &identity);
        self.entries.insert(token.clone(), identity);
        true
    }

    /// 原地更新条目字段（保留令牌值）并重建域名与窗口标签索引。
    pub fn update_entry<F>(&mut self, token: &Token, mutate: F) -> bool
    where
        F: FnOnce(&mut TokenIdentity),
    {
        let Some(mut identity) = self.entries.get(token).cloned() else {
            return false;
        };
        self.remove_indexes(token);
        mutate(&mut identity);
        self.insert_indexes(token, &identity);
        self.entries.insert(token.clone(), identity);
        true
    }

    /// 移除指定令牌及其索引；返回它是否原本存在。
    pub fn revoke(&mut self, token: &Token) -> bool {
        if !self.entries.contains_key(token) {
            return false;
        }
        self.remove_indexes(token);
        self.entries.remove(token).is_some()
    }

    /// 当前有效令牌数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 当前是否没有任何有效令牌。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 记下已结束实例的令牌，后续携带它的请求统一回 NOT_FOUND；超出上限时淘汰最早的记录。
    pub fn mark_ended(&mut self, token: &str) {
        if !self.ended_tokens.insert(token.to_string()) {
            return;
        }
        self.ended_order.push_back(token.to_string());
        while self.ended_order.len() > MAX_ENDED_TOKENS {
            if let Some(expired) = self.ended_order.pop_front() {
                self.ended_tokens.remove(&expired);
            }
        }
    }

    /// 判断令牌是否属于已结束的插件实例。
    pub fn is_ended(&self, token: &str) -> bool {
        self.ended_tokens.contains(token)
    }

    /// 为指定插件域登记 Solo/Weblet 窗口运行态；条目不存在返回 false。
    pub fn set_solo_window(&mut self, domain: &str, runtime: SoloWindowRuntime) -> bool {
        let Some(token) = self.domain_index.get(domain).cloned() else {
            return false;
        };
        let Some(entry) = self
            .entries
            .get_mut(&token)
            .and_then(TokenIdentity::as_plugin_mut)
        else {
            return false;
        };
        entry.solo_window = Some(runtime);
        true
    }

    /// 原地更新指定插件域的 Solo/Weblet 窗口运行态；条目或窗口不存在返回 None。
    pub fn update_solo_window<F, R>(&mut self, domain: &str, mutate: F) -> Option<R>
    where
        F: FnOnce(&mut SoloWindowRuntime) -> R,
    {
        let token = self.domain_index.get(domain)?.clone();
        let entry = self.entries.get_mut(&token)?.as_plugin_mut()?;
        let runtime = entry.solo_window.as_mut()?;
        Some(mutate(runtime))
    }

    /// 从令牌条目取出并移除 Solo/Weblet 窗口运行态。
    pub fn take_solo_window(&mut self, domain: &str) -> Option<SoloWindowRuntime> {
        let token = self.domain_index.get(domain)?.clone();
        let entry = self.entries.get_mut(&token)?.as_plugin_mut()?;
        entry.solo_window.take()
    }

    // 插入条目对应的辅助索引：插件按域、宿主窗口按标签、Solo/Weblet 插件窗口按标签。
    fn insert_indexes(&mut self, token: &Token, identity: &TokenIdentity) {
        if identity.is_plugin()
            && let Some(domain) = identity.domain()
        {
            self.domain_index.insert(domain, token.clone());
        }
        if identity.is_host_window()
            && let Some(label) = identity.window_label()
        {
            self.label_index.insert(label.to_string(), token.clone());
        }
        if identity.is_plugin()
            && identity.window_kind() == WindowKind::Solo
            && let Some(label) = identity.window_label()
        {
            self.plugin_label_index
                .insert(label.to_string(), token.clone());
        }
    }

    // 移除令牌当前对应的辅助索引。
    fn remove_indexes(&mut self, token: &Token) {
        let Some(identity) = self.lookup_ref(token) else {
            return;
        };
        let domain = if identity.is_plugin() {
            identity.domain()
        } else {
            None
        };
        let host_label = if identity.is_host_window() {
            identity.window_label().map(str::to_string)
        } else {
            None
        };
        let plugin_label = if identity.is_plugin() && identity.window_kind() == WindowKind::Solo {
            identity.window_label().map(str::to_string)
        } else {
            None
        };
        if let Some(domain) = domain {
            self.domain_index.remove(&domain);
        }
        if let Some(label) = host_label {
            self.label_index.remove(&label);
        }
        if let Some(label) = plugin_label {
            self.plugin_label_index.remove(&label);
        }
    }
}

mod queries;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::TokenTable;

    // 覆盖：结束令牌可被标记并查询到；未标记的令牌不受影响。
    #[test]
    fn tracks_ended_plugin_tokens() {
        let mut table = TokenTable::new();
        assert!(!table.is_ended("token-a"));
        table.mark_ended("token-a");
        assert!(table.is_ended("token-a"));
        assert!(!table.is_ended("token-b"));
    }

    // 覆盖：已结束令牌超过上限时按先进先出淘汰，最新记录仍可查询。
    #[test]
    fn bounds_ended_plugin_tokens() {
        let mut table = TokenTable::new();
        for index in 0..=super::MAX_ENDED_TOKENS {
            table.mark_ended(&format!("token-{index}"));
        }
        assert!(!table.is_ended("token-0"));
        assert!(table.is_ended("token-1"));
        assert!(table.is_ended(&format!("token-{}", super::MAX_ENDED_TOKENS)));
        assert_eq!(table.ended_tokens.len(), super::MAX_ENDED_TOKENS);
    }
}
