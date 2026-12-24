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

/// 窗口类型：宿主窗口与插件承载窗口共用，令牌按它确定所在位置与窗口类别。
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

/// 宿主窗口条目：控制中心、工作区主窗、独立程序坞/分屏预设窗与各类弹窗。
#[derive(Debug, Clone, PartialEq)]
pub struct HostWindowEntry {
    /// 窗口标签。
    pub window_label: String,
    /// 宿主窗口类型。
    pub window_kind: WindowKind,
    /// 所属工作区；控制中心与全局弹窗为空。
    pub workspace_id: Option<WorkspaceId>,
    /// 通知编号或确认请求编号；仅通知/确认浮窗填写。
    pub subject_id: Option<String>,
}

/// 宿主能力条目：程序坞或分屏预设；寄生形态不注入令牌，独立形态注入页面。
#[derive(Debug, Clone, PartialEq)]
pub struct HostCapabilityEntry {
    /// 宿主能力身份。
    pub capability: HostCapability,
    /// 承载窗口类型（Dock 或 Presets）。
    pub window_kind: WindowKind,
    /// 承载窗口标签；寄生形态也记录主窗标签。
    pub window_label: Option<String>,
    /// 所属工作区。
    pub workspace_id: WorkspaceId,
    /// 是否寄生于主窗（寄生形态不注入令牌）。
    pub embedded: bool,
}

/// 插件实例条目：Dock iframe、Solo 与 Weblet 共用，生命周期与授权快照必填。
#[derive(Debug, Clone, PartialEq)]
pub struct PluginInstanceEntry {
    /// 承载窗口标签。
    pub window_label: String,
    /// 插件承载窗口类型（Solo 或 DockPlugin）。
    pub window_kind: WindowKind,
    /// 所属工作区。
    pub workspace_id: WorkspaceId,
    /// 插件来源。
    pub source: SourceId,
    /// 插件目录名。
    pub plugin_name: PluginName,
    /// 插件当前运行形态。
    pub plugin_mode: PluginMode,
    /// 插件实例由哪个分屏预设启动；非预设启动为空。
    pub preset_id: Option<PresetId>,
    /// 插件实例生命周期状态。
    pub state: InstanceState,
    /// 插件实例启动时间（Unix 毫秒）。
    pub started_at: i64,
    /// 挂在该实例上的页面连接编号。
    pub page_connections: Vec<PageConnectionId>,
    /// 是否已记录启动阶段 `page_ready`。
    pub page_ready_recorded: bool,
    /// 插件实例运行期授权快照。
    pub auth: AuthRecord,
    /// 插件实例运行期生效配置快照。
    pub config: Option<PluginConfig>,
    /// Solo/Weblet 独立窗口运行态；非 Solo 插件为空。
    pub solo_window: Option<SoloWindowRuntime>,
}

/// 内存令牌表条目：按身份分型，非法字段组合在类型上不存在。
#[derive(Debug, Clone, PartialEq)]
pub enum TokenIdentity {
    /// 宿主窗口。
    HostWindow(HostWindowEntry),
    /// 宿主能力（程序坞 / 分屏预设）。
    HostCapability(HostCapabilityEntry),
    /// 插件实例（装箱以缩小枚举体积）。
    Plugin(Box<PluginInstanceEntry>),
}

impl TokenIdentity {
    /// 控制中心窗口条目。
    pub fn control(window_label: String) -> Self {
        Self::HostWindow(HostWindowEntry {
            window_label,
            window_kind: WindowKind::Control,
            workspace_id: None,
            subject_id: None,
        })
    }

    /// 宿主窗口条目统一构造：工作区窗口带 workspace_id，通知/确认浮窗带 subject_id。
    pub fn host_window(
        window_label: String,
        kind: WindowKind,
        workspace_id: Option<WorkspaceId>,
        subject_id: Option<String>,
    ) -> Self {
        Self::HostWindow(HostWindowEntry {
            window_label,
            window_kind: kind,
            workspace_id,
            subject_id,
        })
    }

    /// 宿主能力条目：程序坞或分屏预设；寄生形态不注入令牌，独立形态注入页面。
    pub fn host_capability(
        capability: HostCapability,
        window_kind: WindowKind,
        window_label: Option<String>,
        workspace_id: WorkspaceId,
        embedded: bool,
    ) -> Self {
        Self::HostCapability(HostCapabilityEntry {
            capability,
            window_kind,
            window_label,
            workspace_id,
            embedded,
        })
    }

    /// 插件实例条目：登记时即带生命周期与授权快照，状态从 `loading` 开始。
    pub fn plugin(
        workspace_id: WorkspaceId,
        source: SourceId,
        plugin_name: PluginName,
        mode: PluginMode,
        window_label: String,
        started_at: i64,
        auth: AuthRecord,
    ) -> Self {
        let window_kind = match mode {
            PluginMode::Dock => WindowKind::DockPlugin,
            PluginMode::Solo => WindowKind::Solo,
        };
        Self::Plugin(Box::new(PluginInstanceEntry {
            window_label,
            window_kind,
            workspace_id,
            source,
            plugin_name,
            plugin_mode: mode,
            preset_id: None,
            state: InstanceState::Loading,
            started_at,
            page_connections: Vec::new(),
            page_ready_recorded: false,
            auth,
            config: None,
            solo_window: None,
        }))
    }

    /// 是否为可注入的宿主窗口令牌；寄生形态的能力令牌不算宿主窗口令牌。
    pub fn is_host_window(&self) -> bool {
        match self {
            Self::HostWindow(_) => true,
            Self::HostCapability(entry) => !entry.embedded && entry.window_kind.is_host_window(),
            Self::Plugin(_) => false,
        }
    }

    /// 是否为程序坞或分屏预设的宿主能力令牌。
    pub fn is_capability(&self) -> bool {
        matches!(self, Self::HostCapability(_))
    }

    /// 是否为插件实例令牌。
    pub fn is_plugin(&self) -> bool {
        matches!(self, Self::Plugin(_))
    }

    /// 承载窗口标签；宿主能力条目可能为空。
    pub fn window_label(&self) -> Option<&str> {
        match self {
            Self::HostWindow(entry) => Some(entry.window_label.as_str()),
            Self::HostCapability(entry) => entry.window_label.as_deref(),
            Self::Plugin(entry) => Some(entry.window_label.as_str()),
        }
    }

    /// 窗口或插件承载类型。
    pub fn window_kind(&self) -> WindowKind {
        match self {
            Self::HostWindow(entry) => entry.window_kind,
            Self::HostCapability(entry) => entry.window_kind,
            Self::Plugin(entry) => entry.window_kind,
        }
    }

    /// 所属工作区；控制中心与全局弹窗为空。
    pub fn workspace_id(&self) -> Option<&WorkspaceId> {
        match self {
            Self::HostWindow(entry) => entry.workspace_id.as_ref(),
            Self::HostCapability(entry) => Some(&entry.workspace_id),
            Self::Plugin(entry) => Some(&entry.workspace_id),
        }
    }

    /// 插件来源；非插件为空。
    pub fn source(&self) -> Option<&SourceId> {
        match self {
            Self::Plugin(entry) => Some(&entry.source),
            _ => None,
        }
    }

    /// 插件目录名；非插件为空。
    pub fn plugin_name(&self) -> Option<&PluginName> {
        match self {
            Self::Plugin(entry) => Some(&entry.plugin_name),
            _ => None,
        }
    }

    /// 插件当前运行形态；非插件为空。
    pub fn plugin_mode(&self) -> Option<PluginMode> {
        match self {
            Self::Plugin(entry) => Some(entry.plugin_mode),
            _ => None,
        }
    }

    /// 宿主能力身份；非能力条目为空。
    pub fn capability(&self) -> Option<&HostCapability> {
        match self {
            Self::HostCapability(entry) => Some(&entry.capability),
            _ => None,
        }
    }

    /// 宿主能力是否寄生于主窗；普通窗口与插件为 false。
    pub fn embedded(&self) -> bool {
        match self {
            Self::HostCapability(entry) => entry.embedded,
            _ => false,
        }
    }

    /// 插件实例由哪个分屏预设启动；非预设启动为空。
    pub fn preset_id(&self) -> Option<&PresetId> {
        match self {
            Self::Plugin(entry) => entry.preset_id.as_ref(),
            _ => None,
        }
    }

    /// 通知编号或确认请求编号；仅通知/确认浮窗填写。
    pub fn subject_id(&self) -> Option<&str> {
        match self {
            Self::HostWindow(entry) => entry.subject_id.as_deref(),
            _ => None,
        }
    }

    /// 插件实例生命周期状态；非插件为空。
    pub fn state(&self) -> Option<InstanceState> {
        match self {
            Self::Plugin(entry) => Some(entry.state),
            _ => None,
        }
    }

    /// 插件实例启动时间（Unix 毫秒）；非插件为空。
    pub fn started_at(&self) -> Option<i64> {
        match self {
            Self::Plugin(entry) => Some(entry.started_at),
            _ => None,
        }
    }

    /// 挂在插件实例上的页面连接编号；非插件为空切片。
    pub fn page_connections(&self) -> &[PageConnectionId] {
        match self {
            Self::Plugin(entry) => &entry.page_connections,
            _ => &[],
        }
    }

    /// 是否已记录启动阶段 `page_ready`；非插件为 false。
    pub fn page_ready_recorded(&self) -> bool {
        match self {
            Self::Plugin(entry) => entry.page_ready_recorded,
            _ => false,
        }
    }

    /// 插件实例运行期授权快照；非插件为空。
    pub fn auth(&self) -> Option<&AuthRecord> {
        match self {
            Self::Plugin(entry) => Some(&entry.auth),
            _ => None,
        }
    }

    /// 插件实例运行期配置快照；未设置或非插件为空。
    pub fn config(&self) -> Option<&PluginConfig> {
        match self {
            Self::Plugin(entry) => entry.config.as_ref(),
            _ => None,
        }
    }

    /// Solo/Weblet 独立窗口运行态；非 Solo 插件为空。
    pub fn solo_window(&self) -> Option<&SoloWindowRuntime> {
        match self {
            Self::Plugin(entry) => entry.solo_window.as_ref(),
            _ => None,
        }
    }

    /// 拼出完整插件标识；非插件返回 None。
    pub fn plugin_id(&self) -> Option<PluginId> {
        match self {
            Self::Plugin(entry) => Some(PluginId::from_parts(&entry.source, &entry.plugin_name)),
            _ => None,
        }
    }

    /// 拼出插件域；非插件返回 None。
    pub fn domain(&self) -> Option<String> {
        match self {
            Self::Plugin(entry) => Some(plugin_domain(
                &entry.plugin_name,
                &entry.source,
                &entry.workspace_id,
            )),
            _ => None,
        }
    }

    /// 取插件实例条目的可变引用，供令牌表更新生命周期与运行态字段。
    pub fn as_plugin_mut(&mut self) -> Option<&mut PluginInstanceEntry> {
        match self {
            Self::Plugin(entry) => Some(entry.as_mut()),
            _ => None,
        }
    }

    /// 把实例状态推进到 `ready`；只允许从 `loading` 迁移。
    pub fn mark_ready(&mut self) -> anyhow::Result<()> {
        let Some(entry) = self.as_plugin_mut() else {
            return Err(CogxError::internal("token identity is not a plugin instance").into());
        };
        let mut next = entry.state;
        next.transition(InstanceState::Ready)?;
        entry.state = next;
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
