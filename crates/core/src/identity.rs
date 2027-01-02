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
use crate::source_identity::GITHUB_SOURCE_PREFIX;

/// 控制中心固定使用的域名。
pub const HOST_DOMAIN: &str = "cogx.localhost";
/// 生成令牌遇到冲突时的最大重试次数。
const TOKEN_ISSUE_ATTEMPTS: usize = 8;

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
    /// 独立文件预览窗口。
    FilePreview,
    /// 独立详情窗口（插件详情、分屏预设编辑、说明书）。
    Detail,
    /// Solo 独立插件窗口。
    Solo,
    /// 嵌在工作区窗口里的 Dock iframe。
    DockPlugin,
    /// 全屏铺在显示器桌面层的壁纸窗口。
    Wallpaper,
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
    /// 把插件运行形态映射为承载窗口类型。
    pub fn for_plugin_mode(mode: PluginMode) -> Self {
        match mode {
            PluginMode::Dock => Self::DockPlugin,
            PluginMode::Solo => Self::Solo,
            PluginMode::Wallpaper => Self::Wallpaper,
        }
    }

    /// 稳定文本标识，用于调试输出与日志。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::Workspace => "workspace",
            Self::Dock => "dock",
            Self::Presets => "presets",
            Self::FilePreview => "file-preview",
            Self::Detail => "detail",
            Self::Solo => "solo",
            Self::DockPlugin => "dock-plugin",
            Self::Wallpaper => "wallpaper",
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
                | Self::FilePreview
                | Self::Detail
                | Self::DialogNotify
                | Self::DialogConfirm
                | Self::DialogFault
                | Self::DialogAuth
        )
    }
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
            display_id: None,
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
        let window_kind = WindowKind::for_plugin_mode(mode);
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
            display_id: None,
            launch_id: 0,
        }))
    }

    /// 设置插件实例所在显示器标识（壁纸模式使用）。
    pub fn with_display_id(mut self, display_id: String) -> Self {
        if let Self::Plugin(entry) = &mut self {
            entry.display_id = Some(display_id);
        }
        self
    }

    /// 设置宿主能力所在显示器标识（预设壁纸窗口使用）。
    pub fn with_capability_display_id(mut self, display_id: String) -> Self {
        if let Self::HostCapability(entry) = &mut self {
            entry.display_id = Some(display_id);
        }
        self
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

    /// 壁纸模式所在显示器标识；普通实例与非壁纸能力为空。
    pub fn display_id(&self) -> Option<&str> {
        match self {
            Self::Plugin(entry) => entry.display_id.as_deref(),
            Self::HostCapability(entry) => entry.display_id.as_deref(),
            _ => None,
        }
    }

    /// 插件实例启动代际；非插件为空。
    pub fn launch_id(&self) -> Option<u64> {
        match self {
            Self::Plugin(entry) => Some(entry.launch_id),
            _ => None,
        }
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

/// 拼出插件域：`<插件名>.<命名空间>.<短ID>.localhost`（不带端口）。
///
/// 命名空间为来源标识（普通插件）或开发者云身份（`cog-<slug>`）。
pub fn plugin_domain_for_namespace(
    plugin_name: &PluginName,
    namespace: &str,
    workspace_id: &WorkspaceId,
) -> String {
    format!(
        "{}.{}.{}.localhost",
        plugin_name.as_str(),
        namespace,
        workspace_id.as_str()
    )
}

/// 拼出来源命名空间插件的域：`<插件名>.<来源>.<短ID>.localhost`（不带端口）。
pub fn plugin_domain(
    plugin_name: &PluginName,
    source: &SourceId,
    workspace_id: &WorkspaceId,
) -> String {
    plugin_domain_for_namespace(plugin_name, source.as_str(), workspace_id)
}

/// 按插件标识拼出插件域，兼容来源与开发者两种命名空间。
pub fn plugin_domain_of(
    plugin_id: &PluginId,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<String> {
    let namespace = plugin_id.namespace()?;
    let plugin_name = plugin_id.plugin_name()?;
    Ok(plugin_domain_for_namespace(
        &plugin_name,
        namespace.as_str(),
        workspace_id,
    ))
}

/// `mark_ready` 的结果：是否首次从 loading 切到 ready，以及实例启动时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkReadyOutcome {
    /// 实例登记时的启动时间（Unix 毫秒）。
    pub started_at: i64,
    /// 是否本次从 loading 首次切到 ready。
    pub transitioned: bool,
}

/// 归一化 GitHub 仓库输入并计算来源标识：接受 `owner/repo`、仓库链接、`.git` 后缀与大小写混写。
///
/// 身份输入固定为 `github.com/<owner>/<repo>` 的小写形式，哈希取 128 位十六进制。
pub fn normalize_github_repo(input: &str) -> anyhow::Result<String> {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("github repo must not be empty").into());
    }
    let lower = trimmed.to_ascii_lowercase();
    let path_part = if let Some(rest) = lower.strip_prefix("https://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://") {
        rest
    } else {
        lower.as_str()
    };
    let path_part = path_part
        .strip_prefix("www.github.com/")
        .or_else(|| path_part.strip_prefix("github.com/"))
        .unwrap_or(path_part);
    let path_part = path_part.strip_suffix(".git").unwrap_or(path_part);
    let segments: Vec<&str> = path_part.split('/').collect();
    if segments.len() != 2 {
        return Err(CogxError::invalid_argument("github repo must be in owner/repo format").into());
    }
    let owner = segments[0];
    let repo = segments[1];
    if !is_valid_github_segment(owner) || !is_valid_github_segment(repo) {
        return Err(CogxError::invalid_argument(
            "github repo owner and name may contain only lowercase letters, digits, hyphens, underscores and dots",
        )
        .into());
    }
    Ok(format!("{owner}/{repo}"))
}

// GitHub 仓库段字符校验：字母数字、连字符、下划线与点，首尾不能是连字符或点。
fn is_valid_github_segment(value: &str) -> bool {
    if value.is_empty() || value.len() > 100 {
        return false;
    }
    let bytes = value.as_bytes();
    let valid_edge = |byte: u8| byte.is_ascii_alphanumeric();
    if !valid_edge(bytes[0]) || !valid_edge(bytes[bytes.len() - 1]) {
        return false;
    }
    bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.'))
}

/// 由 GitHub 仓库输入计算来源标识：`github-` + `github.com/<owner>/<repo>` 的 128 位哈希。
pub fn github_source_id_for_repo(input: &str) -> anyhow::Result<(String, SourceId)> {
    let repo = normalize_github_repo(input)?;
    let identity_input = format!("github.com/{repo}");
    let hash = crate::source_identity::sha256_hex_32(identity_input.as_bytes());
    let source_id = SourceId::parse(&format!("{GITHUB_SOURCE_PREFIX}{hash}"))?;
    Ok((repo, source_id))
}

mod entries;
mod table;
mod token;
pub use entries::HostCapability;
pub use entries::HostCapabilityEntry;
pub use entries::HostWindowEntry;
pub use entries::PluginInstanceEntry;
pub use entries::SoloWindowRuntime;
pub use table::TokenTable;
pub use token::Token;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
