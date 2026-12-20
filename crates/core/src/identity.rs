use std::collections::HashMap;
use std::fmt;

use crate::contract::AuthRecord;
use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

/// 控制中心固定使用的域名。
pub const HOST_DOMAIN: &str = "cogx.localhost";
/// 通知与确认浮窗使用的宿主子域，归属控制中心。
pub const DIALOG_DOMAIN: &str = "dialog.cogx.localhost";
/// 令牌随机字节数：16 字节生成 32 位十六进制字符串。
const TOKEN_BYTES: usize = 16;
const TOKEN_HEX_LEN: usize = 32;
/// 生成令牌遇到冲突时的最大重试次数。
const TOKEN_ISSUE_ATTEMPTS: usize = 8;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// 令牌。
///
/// 只在内存中流转，不实现序列化；`Debug` 固定脱敏，避免误进日志。
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Token(String);

impl Token {
    /// 用系统安全随机源生成 32 位小写十六进制令牌。
    pub fn generate() -> anyhow::Result<Self> {
        let mut bytes = [0u8; TOKEN_BYTES];
        // 使用系统安全随机源；失败直接当内部错误上抛，不降级。
        getrandom::fill(&mut bytes).map_err(|error| {
            CogxError::internal(format!("failed to read system random source: {error}"))
        })?;
        Ok(Self::from_bytes(&bytes))
    }

    /// 解析 32 位小写十六进制令牌文本；长度或字符不合规一律参数错误。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if !crate::validation::is_lower_hex_32(value) {
            return Err(
                CogxError::invalid_argument("token must be 32 lowercase hex characters").into(),
            );
        }
        Ok(Self(value.to_string()))
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let mut output = String::with_capacity(TOKEN_HEX_LEN);
        for byte in bytes {
            output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
            output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
        }
        Self(output)
    }

    /// 令牌文本，用于引导数据注入与日志脱敏前的内部拼接。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Token(***)")
    }
}

/// 窗口类型：宿主窗口与插件承载窗口共用，令牌按它确定所在位置与 API 作用域。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowKind {
    /// 控制中心窗口。
    Control,
    /// 工作区主窗。
    Workspace,
    /// 独立 Dock 窗口。
    Dock,
    /// 分屏预设窗口。
    Presets,
    /// Solo 独立插件窗口。
    Solo,
    /// 嵌在工作区窗口里的 Dock iframe。
    DockPlugin,
    /// 通知卡窗。
    DialogNotify,
    /// 确认浮窗。
    DialogConfirm,
    /// 插件故障弹窗。
    DialogFault,
}

impl WindowKind {
    /// 稳定文本标识，用于调试输出与日志。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::Workspace => "workspace",
            Self::Dock => "dock",
            Self::Presets => "presets",
            Self::Solo => "solo",
            Self::DockPlugin => "dock-plugin",
            Self::DialogNotify => "dialog-notify",
            Self::DialogConfirm => "dialog-confirm",
            Self::DialogFault => "dialog-fault",
        }
    }

    /// 是否为宿主窗口：控制中心、工作区/预设窗与通知/确认/故障浮窗；Solo/Dock 属于插件承载窗口。
    pub fn is_host_window(&self) -> bool {
        matches!(
            self,
            Self::Control
                | Self::Workspace
                | Self::Dock
                | Self::Presets
                | Self::DialogNotify
                | Self::DialogConfirm
                | Self::DialogFault
        )
    }
}

/// 宿主能力身份：程序坞与分屏预设共用令牌表管理状态与形态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCapability {
    /// 工作区程序坞。
    Dock,
    /// 分屏预设。
    Preset(PresetId),
}

/// 内存令牌表条目：宿主窗口与插件实例共用同一结构，不相关字段留空。
///
/// 身份字段（窗口标签、类型、工作区、插件标识、模式、编号）与生命周期字段
/// （状态、启动时间、页面连接、授权快照）全部放在同一个条目里，查询以令牌为中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenIdentity {
    /// 所属窗口标签；无窗口归属时为空。
    pub window_label: Option<String>,
    /// 窗口或插件承载类型。
    pub window_kind: Option<WindowKind>,
    /// 所属工作区；控制中心与通知/确认浮窗为空。
    pub workspace_id: Option<WorkspaceId>,
    /// 插件来源；宿主窗口为空。
    pub source: Option<SourceId>,
    /// 插件目录名；宿主窗口为空。
    pub plugin_name: Option<PluginName>,
    /// 插件当前运行形态；宿主窗口为空。
    pub plugin_mode: Option<PluginMode>,
    /// 宿主能力身份；普通宿主窗口与插件实例为空。
    pub capability: Option<HostCapability>,
    /// 宿主能力是否寄生于主窗（寄生形态不注入令牌）；普通窗口为 false。
    pub embedded: bool,
    /// 插件实例由哪个分屏预设启动；非预设启动为空。
    pub preset_id: Option<PresetId>,
    /// 通知编号或确认请求编号；仅通知/确认浮窗填写。
    pub subject_id: Option<String>,
    /// 插件实例生命周期状态；宿主窗口为空。
    pub state: Option<InstanceState>,
    /// 插件实例启动时间（Unix 毫秒）；宿主窗口为空。
    pub started_at: Option<i64>,
    /// 挂在该实例上的页面连接编号；宿主窗口为空。
    pub page_connections: Vec<PageConnectionId>,
    /// 是否已记录启动阶段 `page_ready`；宿主窗口为空。
    pub page_ready_recorded: bool,
    /// 插件实例运行期授权快照；宿主窗口为空。
    pub auth: Option<AuthRecord>,
}

impl TokenIdentity {
    /// 控制中心窗口条目：可调用全量宿主 API。
    pub fn control(window_label: String) -> Self {
        Self {
            window_label: Some(window_label),
            window_kind: Some(WindowKind::Control),
            workspace_id: None,
            source: None,
            plugin_name: None,
            plugin_mode: None,
            capability: None,
            embedded: false,
            preset_id: None,
            subject_id: None,
            state: None,
            started_at: None,
            page_connections: Vec::new(),
            page_ready_recorded: false,
            auth: None,
        }
    }

    /// 宿主窗口条目统一构造：工作区窗口带 workspace_id，通知/确认浮窗带 subject_id。
    pub fn host_window(
        window_label: String,
        kind: WindowKind,
        workspace_id: Option<WorkspaceId>,
        subject_id: Option<String>,
    ) -> Self {
        Self {
            window_label: Some(window_label),
            window_kind: Some(kind),
            workspace_id,
            source: None,
            plugin_name: None,
            plugin_mode: None,
            capability: None,
            embedded: false,
            preset_id: None,
            subject_id,
            state: None,
            started_at: None,
            page_connections: Vec::new(),
            page_ready_recorded: false,
            auth: None,
        }
    }

    /// 宿主能力条目：程序坞或分屏预设；寄生形态不注入令牌，独立形态注入页面。
    pub fn host_capability(
        capability: HostCapability,
        window_kind: WindowKind,
        window_label: Option<String>,
        workspace_id: WorkspaceId,
        embedded: bool,
    ) -> Self {
        Self {
            window_label,
            window_kind: Some(window_kind),
            workspace_id: Some(workspace_id),
            source: None,
            plugin_name: None,
            plugin_mode: None,
            capability: Some(capability),
            embedded,
            preset_id: None,
            subject_id: None,
            state: None,
            started_at: None,
            page_connections: Vec::new(),
            page_ready_recorded: false,
            auth: None,
        }
    }

    /// 插件实例条目：同一实例切换形态时由令牌表原地更新位置字段。
    pub fn plugin(
        workspace_id: WorkspaceId,
        source: SourceId,
        plugin_name: PluginName,
        mode: PluginMode,
        window_label: String,
    ) -> Self {
        let window_kind = match mode {
            PluginMode::Dock => WindowKind::DockPlugin,
            PluginMode::Solo => WindowKind::Solo,
        };
        Self {
            window_label: Some(window_label),
            window_kind: Some(window_kind),
            workspace_id: Some(workspace_id),
            source: Some(source),
            plugin_name: Some(plugin_name),
            plugin_mode: Some(mode),
            capability: None,
            embedded: false,
            preset_id: None,
            subject_id: None,
            state: None,
            started_at: None,
            page_connections: Vec::new(),
            page_ready_recorded: false,
            auth: None,
        }
    }

    /// 为插件条目填入实例生命周期与授权快照，instance 状态从 `loading` 开始。
    pub fn into_instance(mut self, started_at: i64, auth: AuthRecord) -> Self {
        self.state = Some(InstanceState::Loading);
        self.started_at = Some(started_at);
        self.auth = Some(auth);
        self
    }

    /// 是否为可注入的宿主窗口令牌；寄生形态的能力令牌不算宿主窗口令牌。
    pub fn is_host_window(&self) -> bool {
        self.source.is_none()
            && self.plugin_name.is_none()
            && !self.embedded
            && self
                .window_kind
                .map(|kind| kind.is_host_window())
                .unwrap_or(false)
    }

    /// 是否为程序坞或分屏预设的宿主能力令牌。
    pub fn is_capability(&self) -> bool {
        self.capability.is_some()
    }

    /// 是否为插件实例令牌。
    pub fn is_plugin(&self) -> bool {
        self.source.is_some() && self.plugin_name.is_some()
    }

    /// 拼出完整插件标识；字段不全返回 None。
    pub fn plugin_id(&self) -> Option<PluginId> {
        let source = self.source.as_ref()?;
        let plugin_name = self.plugin_name.as_ref()?;
        Some(PluginId::from_parts(source, plugin_name))
    }

    /// 拼出插件域；字段不全返回 None。
    pub fn domain(&self) -> Option<String> {
        let workspace_id = self.workspace_id.as_ref()?;
        let source = self.source.as_ref()?;
        let plugin_name = self.plugin_name.as_ref()?;
        Some(plugin_domain(plugin_name, source, workspace_id))
    }

    /// 把实例状态推进到 `ready`；只允许从 `loading` 迁移。
    pub fn mark_ready(&mut self) -> anyhow::Result<()> {
        let current = self.state.unwrap_or(InstanceState::Loading);
        let mut next = current;
        next.transition(InstanceState::Ready)?;
        self.state = Some(next);
        Ok(())
    }
}

/// 拼出插件域：`<插件名>.<来源>.<短ID>.localhost`（不带端口）。
pub fn plugin_domain(
    plugin_name: &PluginName,
    source: &SourceId,
    workspace_id: &WorkspaceId,
) -> String {
    format!(
        "{}.{}.{}.localhost",
        plugin_name.as_str(),
        source.as_str(),
        workspace_id.as_str()
    )
}

/// `mark_ready` 的结果：是否首次从 loading 切到 ready，以及实例启动时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkReadyOutcome {
    pub started_at: i64,
    pub transitioned: bool,
}

/// 内存令牌表：以令牌为键，管理宿主窗口与插件实例的身份锚点、生命周期与运行期授权快照。
#[derive(Debug, Default)]
pub struct TokenTable {
    /// 令牌到统一条目的主表。
    entries: HashMap<Token, TokenIdentity>,
    /// 插件域到令牌的辅助索引。
    domain_index: HashMap<String, Token>,
    /// 宿主窗口标签到令牌的辅助索引。
    label_index: HashMap<String, Token>,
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
            && let Some(label) = &identity.window_label
            && self.label_index.contains_key(label)
        {
            return Err(CogxError::invalid_argument(format!(
                "window label already has a token: {label}"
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
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        self.find_by_domain(&domain)
    }

    /// 按页面连接查所属插件条目。
    pub fn lookup_by_connection(&self, connection_id: PageConnectionId) -> Option<TokenIdentity> {
        for entry in self.entries.values() {
            if entry.page_connections.contains(&connection_id) {
                return Some(entry.clone());
            }
        }
        None
    }

    /// 返回某工作区运行中的插件标识（按字典序）。
    pub fn running_plugin_ids(&self, workspace_id: &WorkspaceId) -> Vec<PluginId> {
        let mut ids: Vec<PluginId> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_plugin()
                && entry.workspace_id.as_ref() == Some(workspace_id)
                && let Some(plugin_id) = entry.plugin_id()
            {
                ids.push(plugin_id);
            }
        }
        ids.sort();
        ids
    }

    /// 返回全部插件条目快照（按域名排序，便于稳定输出）。
    pub fn plugin_instances(&self) -> Vec<TokenIdentity> {
        let mut items: Vec<TokenIdentity> = Vec::new();
        for entry in self.entries.values() {
            if entry.is_plugin() {
                items.push(entry.clone());
            }
        }
        items.sort_by_key(|entry| entry.domain().unwrap_or_default());
        items
    }

    /// 返回全部条目快照（按窗口标签/域名排序），供窗口存活判断与测试使用。
    pub fn all_entries(&self) -> Vec<TokenIdentity> {
        let mut items: Vec<TokenIdentity> = self.entries.values().cloned().collect();
        items.sort_by_key(|entry| entry.domain().unwrap_or_default());
        items
    }

    /// 把页面连接挂到插件条目上；条目不存在时返回 false。
    pub fn add_connection(&mut self, domain: &str, connection_id: PageConnectionId) -> bool {
        let Some(token) = self.domain_index.get(domain).cloned() else {
            return false;
        };
        let Some(entry) = self.entries.get_mut(&token) else {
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
            entry.page_connections.retain(|item| item != &connection_id);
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
        let was_loading = entry.state.unwrap_or(InstanceState::Loading) == InstanceState::Loading;
        entry.mark_ready()?;
        let started_at = entry.started_at.ok_or_else(|| {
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
        if let Some(entry) = self.entries.get_mut(&token) {
            entry.auth = Some(auth);
            return true;
        }
        false
    }

    /// 按插件域移除条目并清理索引；返回令牌与条目快照。
    pub fn remove_by_domain(&mut self, domain: &str) -> Option<(Token, TokenIdentity)> {
        let token = self.domain_index.remove(domain)?;
        let entry = self.entries.remove(&token)?;
        if let Some(label) = &entry.window_label
            && entry.is_host_window()
        {
            self.label_index.remove(label);
        }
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

    /// 按工作区与宿主能力查找令牌与条目快照；没有返回 None。
    pub fn find_capability(
        &self,
        workspace_id: &WorkspaceId,
        capability: &HostCapability,
    ) -> Option<(Token, TokenIdentity)> {
        for (token, entry) in &self.entries {
            if entry.workspace_id.as_ref() == Some(workspace_id)
                && entry.capability.as_ref() == Some(capability)
            {
                return Some((token.clone(), entry.clone()));
            }
        }
        None
    }

    /// 返回某工作区全部宿主能力令牌与条目快照。
    pub fn capability_entries(&self, workspace_id: &WorkspaceId) -> Vec<(Token, TokenIdentity)> {
        let mut items: Vec<(Token, TokenIdentity)> = Vec::new();
        for (token, entry) in &self.entries {
            if entry.workspace_id.as_ref() == Some(workspace_id) && entry.is_capability() {
                items.push((token.clone(), entry.clone()));
            }
        }
        items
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

    // 插入条目对应的辅助索引：插件按域、宿主窗口按标签。
    fn insert_indexes(&mut self, token: &Token, identity: &TokenIdentity) {
        if identity.is_plugin()
            && let Some(domain) = identity.domain()
        {
            self.domain_index.insert(domain, token.clone());
        }
        if identity.is_host_window()
            && let Some(label) = &identity.window_label
        {
            self.label_index.insert(label.clone(), token.clone());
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
        let label = if identity.is_host_window() {
            identity.window_label.clone()
        } else {
            None
        };
        if let Some(domain) = domain {
            self.domain_index.remove(&domain);
        }
        if let Some(label) = label {
            self.label_index.remove(&label);
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
