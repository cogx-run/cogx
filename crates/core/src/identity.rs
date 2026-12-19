use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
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

/// 实例令牌。
///
/// 只在内存中流转，不实现序列化；`Debug` 固定脱敏，避免误进日志。
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Token(String);

impl Token {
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
}

impl WindowKind {
    /// 稳定文本标识，用于调试输出与日志。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::Workspace => "workspace",
            Self::Presets => "presets",
            Self::Solo => "solo",
            Self::DockPlugin => "dock-plugin",
            Self::DialogNotify => "dialog-notify",
            Self::DialogConfirm => "dialog-confirm",
        }
    }

    /// 是否为宿主窗口：控制中心、工作区/预设窗与通知/确认浮窗；Solo/Dock 属于插件承载窗口。
    pub fn is_host_window(&self) -> bool {
        matches!(
            self,
            Self::Control
                | Self::Workspace
                | Self::Presets
                | Self::DialogNotify
                | Self::DialogConfirm
        )
    }
}

/// 令牌表里保存的统一身份信息。
///
/// 宿主窗口令牌与插件实例令牌共用同一结构，不相关字段留空：
/// 宿主窗口按窗口标签与类型区分，插件实例额外记录工作区、来源、插件名与运行形态。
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
    /// 通知编号或确认请求编号；仅通知/确认浮窗填写。
    pub subject_id: Option<String>,
}

impl TokenIdentity {
    /// 控制中心窗口令牌：可调用全量宿主 API。
    pub fn control(window_label: String) -> Self {
        Self {
            window_label: Some(window_label),
            window_kind: Some(WindowKind::Control),
            workspace_id: None,
            source: None,
            plugin_name: None,
            plugin_mode: None,
            subject_id: None,
        }
    }

    /// 宿主窗口令牌统一构造：工作区窗口带 workspace_id，通知/确认浮窗带 subject_id。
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
            subject_id,
        }
    }

    /// 插件实例令牌：记录实例所在位置；同一实例切换形态时由令牌表原地更新这些位置字段。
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
            subject_id: None,
        }
    }

    /// 是否为宿主窗口令牌。
    pub fn is_host_window(&self) -> bool {
        self.source.is_none()
            && self.plugin_name.is_none()
            && self
                .window_kind
                .map(|kind| kind.is_host_window())
                .unwrap_or(false)
    }

    /// 是否为插件实例令牌。
    pub fn is_plugin(&self) -> bool {
        self.source.is_some() && self.plugin_name.is_some()
    }

    pub fn plugin_id(&self) -> Option<PluginId> {
        let source = self.source.as_ref()?;
        let plugin_name = self.plugin_name.as_ref()?;
        Some(PluginId::from_parts(source, plugin_name))
    }

    pub fn domain(&self) -> Option<String> {
        let workspace_id = self.workspace_id.as_ref()?;
        let source = self.source.as_ref()?;
        let plugin_name = self.plugin_name.as_ref()?;
        Some(plugin_domain(plugin_name, source, workspace_id))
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

/// 运行实例：内存结构，不落盘、不序列化。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningInstance {
    /// 所属工作区。
    pub workspace_id: WorkspaceId,
    /// 由来源与插件名拼出的插件标识。
    pub plugin_id: PluginId,
    pub source: SourceId,
    pub plugin_name: PluginName,
    pub mode: PluginMode,
    /// 承载该实例的宿主窗口标签。
    pub window_label: String,
    /// 当前代际的访问令牌。
    pub token: Token,
    /// 挂在该实例上的页面连接编号。
    pub page_connections: Vec<PageConnectionId>,
    /// 实例启动时间（Unix 毫秒），用于计算启动耗时。
    pub started_at: i64,
    pub state: InstanceState,
    /// 是否已记录启动阶段的 `page_ready`；多页面导航不重复记启动耗时。
    pub page_ready_recorded: bool,
}

impl RunningInstance {
    pub fn new(
        workspace_id: WorkspaceId,
        source: SourceId,
        plugin_name: PluginName,
        mode: PluginMode,
        window_label: String,
        token: Token,
        started_at: i64,
    ) -> Self {
        // 插件标识在这里一次拼好，运行期查询不再拆分 source 与 plugin_name。
        let plugin_id = PluginId::from_parts(&source, &plugin_name);
        Self {
            workspace_id,
            plugin_id,
            source,
            plugin_name,
            mode,
            window_label,
            token,
            page_connections: Vec::new(),
            started_at,
            state: InstanceState::Loading,
            page_ready_recorded: false,
        }
    }

    pub fn mark_ready(&mut self) -> anyhow::Result<()> {
        self.state.transition(InstanceState::Ready)
    }

    /// 当前实例对应的插件域，实例表以此为唯一键。
    pub fn domain(&self) -> String {
        plugin_domain(&self.plugin_name, &self.source, &self.workspace_id)
    }
}

/// `mark_ready` 的结果：是否首次从 loading 切到 ready，以及实例启动时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkReadyOutcome {
    pub started_at: i64,
    pub transitioned: bool,
}

/// 实例表：以插件域为唯一键，保证同一域只对应一个运行实例。
#[derive(Debug, Default)]
pub struct InstanceTable {
    entries: HashMap<String, RunningInstance>,
}

impl InstanceTable {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// 登记实例；同域已存在时直接拒绝。
    pub fn register(&mut self, instance: RunningInstance) -> anyhow::Result<()> {
        let domain = instance.domain();
        if self.entries.contains_key(&domain) {
            return Err(CogxError::invalid_argument(format!(
                "instance domain already occupied: {domain}"
            ))
            .into());
        }
        self.entries.insert(domain, instance);
        Ok(())
    }

    /// 按插件域查运行实例；Host 路由与令牌身份都依赖这一映射。
    pub fn lookup_by_domain(&self, domain: &str) -> Option<&RunningInstance> {
        self.entries.get(domain)
    }

    /// 按页面连接查所属实例；心跳故障时把连接还原为工作区与插件。
    pub fn lookup_by_connection(&self, connection: PageConnectionId) -> Option<&RunningInstance> {
        self.entries
            .values()
            .find(|instance| instance.page_connections.contains(&connection))
    }

    /// 把实例从 loading 切到 ready；重复握手保持 ready，不重复认为首次切换。
    pub fn mark_ready(&mut self, domain: &str) -> anyhow::Result<MarkReadyOutcome> {
        let Some(instance) = self.entries.get_mut(domain) else {
            return Err(CogxError::not_found(format!("instance not found: {domain}")).into());
        };
        let was_loading = instance.state == InstanceState::Loading;
        instance.mark_ready()?;
        Ok(MarkReadyOutcome {
            started_at: instance.started_at,
            transitioned: was_loading,
        })
    }

    /// 记录启动阶段的 `page_ready`：首次调用返回 true，重复调用返回 false。
    pub fn mark_page_ready(&mut self, domain: &str) -> anyhow::Result<bool> {
        let Some(instance) = self.entries.get_mut(domain) else {
            return Err(CogxError::not_found(format!("instance not found: {domain}")).into());
        };
        if instance.page_ready_recorded {
            return Ok(false);
        }
        instance.page_ready_recorded = true;
        Ok(true)
    }

    pub fn remove_by_domain(&mut self, domain: &str) -> Option<RunningInstance> {
        self.entries.remove(domain)
    }

    /// 把页面连接挂到实例上；连接已记录时不重复添加。
    pub fn add_connection(&mut self, domain: &str, connection: PageConnectionId) -> bool {
        let Some(instance) = self.entries.get_mut(domain) else {
            return false;
        };
        if !instance.page_connections.contains(&connection) {
            instance.page_connections.push(connection);
        }
        true
    }

    /// 连接断开时从所有实例的页面连接集合里移除。
    pub fn detach_connection(&mut self, connection: PageConnectionId) {
        for instance in self.entries.values_mut() {
            instance.page_connections.retain(|item| item != &connection);
        }
    }

    /// 返回某个工作区内运行中的插件标识（按字典序）。
    pub fn running_plugin_ids(&self, workspace_id: &WorkspaceId) -> Vec<PluginId> {
        let mut ids: Vec<PluginId> = Vec::new();
        for instance in self.entries.values() {
            if &instance.workspace_id != workspace_id {
                continue;
            }
            ids.push(instance.plugin_id.clone());
        }
        ids.sort();
        ids
    }

    /// 返回所有实例，按域名排序，便于稳定输出。
    pub fn all(&self) -> Vec<&RunningInstance> {
        let mut instances: Vec<&RunningInstance> = Vec::new();
        for instance in self.entries.values() {
            instances.push(instance);
        }
        instances.sort_by_key(|left| left.domain());
        instances
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 令牌内存表：宿主与插件共用同一张表。
#[derive(Debug, Default)]
pub struct TokenTable {
    entries: HashMap<Token, Arc<TokenIdentity>>,
}

impl TokenTable {
    /// 创建空令牌表。
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// 生成新令牌并登记身份；撞 token 时重新生成。
    pub fn issue(&mut self, identity: TokenIdentity) -> anyhow::Result<Token> {
        let identity = Arc::new(identity);
        for _ in 0..TOKEN_ISSUE_ATTEMPTS {
            let token = Token::generate()?;
            if self.entries.contains_key(&token) {
                continue;
            }
            self.entries.insert(token.clone(), Arc::clone(&identity));
            return Ok(token);
        }
        Err(CogxError::internal("failed to issue unique token").into())
    }

    /// 按令牌查身份；查不到返回 None。
    pub fn lookup(&self, token: &Token) -> Option<Arc<TokenIdentity>> {
        self.entries.get(token).cloned()
    }

    /// 原地替换令牌身份：插件形态切换只更新位置元数据，不换令牌；令牌不存在返回 false。
    pub fn update_identity(&mut self, token: &Token, identity: TokenIdentity) -> bool {
        match self.entries.get_mut(token) {
            Some(slot) => {
                *slot = Arc::new(identity);
                true
            }
            None => false,
        }
    }

    /// 移除指定令牌；返回它是否原本存在。
    pub fn revoke(&mut self, token: &Token) -> bool {
        self.entries.remove(token).is_some()
    }

    /// 当前有效令牌数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests;
