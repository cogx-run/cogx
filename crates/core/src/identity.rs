use std::fmt;
use std::path::PathBuf;

use crate::contract::AuthRecord;
use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

/// 控制中心固定使用的域名。
pub const HOST_DOMAIN: &str = "cogx.localhost";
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
    /// 插件授权提示窗。
    DialogAuth,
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
            Self::DialogAuth => "dialog-auth",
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
                | Self::DialogAuth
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

/// Solo/Weblet 窗口运行态：随插件令牌条目存放在同一张内存表里。
#[derive(Debug, Clone, PartialEq)]
pub struct SoloWindowRuntime {
    /// 插件域。
    pub domain: String,
    /// 窗口标签。
    pub label: String,
    /// 所属工作区。
    pub workspace_id: WorkspaceId,
    /// 插件标识。
    pub plugin_id: PluginId,
    /// 工作区根目录。
    pub workspace_root: PathBuf,
    /// 窗口标题。
    pub title: String,
    /// 是否为 Weblet 窗口。
    pub is_weblet: bool,
    /// 默认透明背景标记。
    pub transparent_default: bool,
    /// 开发者工具是否打开。
    pub devtools_open: bool,
    /// 当前是否置顶。
    pub always_on_top: bool,
    /// 当前是否鼠标穿透。
    pub click_through: bool,
    /// 当前是否保留系统边框。
    pub frame: bool,
    /// 当前背景不透明度（0–1）。
    pub opacity: f64,
    /// 当前背景颜色（`#RRGGBB`）。
    pub background_color: Option<String>,
    /// 当前窗口是否可见。
    pub visible: bool,
}

/// 内存令牌表条目：宿主窗口与插件实例共用同一结构，不相关字段留空。
///
/// 身份字段（窗口标签、类型、工作区、插件标识、模式、编号）与生命周期字段
/// （状态、启动时间、页面连接、授权快照）全部放在同一个条目里，查询以令牌为中心。
#[derive(Debug, Clone, PartialEq)]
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
    /// 插件实例运行期生效配置快照；宿主窗口为空。
    pub config: Option<PluginConfig>,
    /// Solo/Weblet 独立窗口运行态；非 Solo 插件为空。
    pub solo_window: Option<SoloWindowRuntime>,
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
            config: None,
            solo_window: None,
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
            config: None,
            solo_window: None,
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
            config: None,
            solo_window: None,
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
            config: None,
            solo_window: None,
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
    /// 实例登记时的启动时间（Unix 毫秒）。
    pub started_at: i64,
    /// 是否本次从 loading 首次切到 ready。
    pub transitioned: bool,
}

mod table;
pub use table::TokenTable;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
