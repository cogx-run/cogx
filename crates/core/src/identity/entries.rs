//! 内存令牌表的条目类型：宿主窗口、宿主能力与插件实例，公共字段按类型分型。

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

use super::WindowKind;

/// 宿主能力身份：程序坞与场景预设共用令牌表管理状态与形态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCapability {
    /// 工作区程序坞。
    Dock,
    /// 场景预设。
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

/// 宿主窗口条目：控制中心、工作区主窗、独立程序坞/场景预设窗与各类弹窗。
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

/// 宿主能力条目：程序坞或场景预设；寄生形态不注入令牌，独立形态注入页面。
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
    /// 插件实例由哪个场景预设启动；非预设启动为空。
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
