// 宿主 API 请求参数：工作区、数据、插件与窗口相关参数集中在这里，其余资源参数在子模块。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::config::PluginConfig;
use crate::contract::detail::DetailKind;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginMode;
use crate::contract::identifiers::WorkspaceId;

mod dialog;
mod launcher;
mod lists;
mod resources;
mod theme;
mod wallpaper;

pub use crate::contract::paging::SortOrder;
pub use dialog::{
    DialogNativeAlertParams, DialogPickDirectoryParams, DialogPickFilesParams, DialogResolveParams,
    NotifyAckAction,
};
pub use launcher::{
    LauncherAddParams, LauncherIdParams, LauncherLaunchParams, LauncherUpdateParams,
};
pub use lists::{
    DataResidualsParams, PermissionListParams, PluginInstanceListParams, PluginListParams,
    PresetListParams, SourceListParams, UiListParams, WorkspaceListParams,
};
pub use resources::{
    BackupCleanupParams, BackupDeleteParams, BackupListParams, BackupRestoreParams,
    CacheCleanParams, CacheListParams, DockSaveParams, LogCleanupParams, LogDirTarget,
    LogExportParams, LogFilter, LogListParams, LogOpenDirParams, PermissionPathParams,
    PermissionSaveParams, PresetRunParams, PresetSaveParams, PresetSlotParams, PresetTargetParams,
    SettingsUpdateParams, SourceIdParams, SourceRegisterParams, SourceRenameParams,
    SystemAutostartSetParams, TrashEntryParams, TrashListParams, TrashSoftDeleteParams,
};
pub use theme::{
    ThemeCloneParams, ThemeContextUpdateParams, ThemeDeleteParams, ThemeDetailParams,
    ThemeListParams, ThemeScheduleSaveParams, ThemeSelectParams, UiDetailParams, UiSelectParams,
    WindowDevtoolsOpenParams,
};
pub use wallpaper::{WallpaperDisplayParams, WallpaperListParams, WallpaperUpdateParams};

// serde 跳过默认 false 字段的判定函数，供各参数模块复用。
pub(super) fn is_false(value: &bool) -> bool {
    !*value
}

/// `workspace.create` 请求：登记新工作区目录。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceCreateParams {
    /// 工作区目录路径。
    pub path: String,
    /// 用户可见名称；缺省取目录名。
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
}

/// `workspace.check_path` 请求：检查目录是否可用于登记。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspacePathCheckParams {
    /// 待检查的目录路径。
    pub path: String,
}

/// 只携带工作区短 ID 的请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceIdParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
}

/// `workspace.close` 请求：关闭工作区主窗，可选联动关闭工作区内全部插件。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WorkspaceCloseParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 为 true 时同时关闭承载窗口并终止工作区内全部插件运行；不传等同 false。
    #[serde(default)]
    pub stop_plugins: Option<bool>,
}

/// `workspace.move` / `workspace.relocate` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspacePathParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 新目录路径。
    pub path: String,
}

/// `workspace.files.list` 请求：列出工作区目录的单层内容。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceFileListParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 相对工作区根的目录路径；空字符串表示根目录。
    pub path: String,
}

/// `workspace.files.read` 请求：读取工作区文件的只读预览。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceFileReadParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 相对工作区根的文件路径。
    pub path: String,
}

/// `workspace.files.open` 请求：交给 Rust 解析文件处理器并打开或激活文件标签页。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceFileOpenParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 相对工作区根的文件路径。
    pub path: String,
}

/// `workspace.files.open_with` 请求：用指定启动器或系统默认程序打开工作区文件。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WorkspaceFileOpenWithParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 相对工作区根的文件路径。
    pub path: String,
    /// 启动器标识；不传表示使用系统默认程序打开。
    #[serde(default)]
    #[ts(optional)]
    pub launcher_id: Option<String>,
}

/// `workspace.tabs.activate` / `workspace.tabs.close` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceTabTargetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标标签页标识。
    pub tab_id: String,
}

/// `workspace.tabs.reorder` 请求：仅调整内存中的标签顺序，不落盘。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceTabsReorderParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 新的标签页标识顺序。
    pub tab_ids: Vec<String>,
}

/// `workspace.tabs.close_all` 请求：关闭全部标签（含文件预览）。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceTabsCloseAllParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
}

/// `workspace.files.search` 请求：按关键字搜索工作区文件名与文本内容。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WorkspaceFileSearchParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字；空串返回空结果。
    pub query: String,
    /// 最大返回条数；不传时使用默认值 50。
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `workspace.reorder` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceReorderParams {
    /// 新的工作区顺序。
    pub workspace_ids: Vec<WorkspaceId>,
}

/// `workspace.update` 请求：只更新传入的字段。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WorkspaceUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 新的显示名；不传表示不改。
    #[serde(default)]
    pub name: Option<String>,
    /// 升级或重新导入时是否清空授权；不传表示不改。
    #[serde(default)]
    pub clear_auth_on_update: Option<bool>,
    /// 打开工作区时同时使用的程序标识列表；不传表示不改。
    #[serde(default)]
    pub open_with: Option<Vec<String>>,
    /// 关闭工作区主窗时是否保留标签栏；不传表示不改。
    #[serde(default)]
    pub keep_tabs_on_close: Option<bool>,
    /// 随工作区主窗启动的插件或分屏预设目标列表；不传表示不改。
    #[serde(default)]
    pub auto_start: Option<Vec<crate::contract::StartupTarget>>,
    /// 文件后缀预览与打开方式规则；不传表示不改。
    #[serde(default)]
    pub file_open: Option<crate::contract::FileOpenPreferences>,
}

/// `data.cleanup` 的清理目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkspaceCleanupTarget {
    /// 重置插件配置为默认值。
    Config,
    /// 删除插件数据空间。
    Storage,
    /// 清除插件授权。
    Auth,
    /// 清理工作区全部残留数据与授权。
    All,
}

/// `data.report` 请求：读取工作区占用报告，可选记录一次 usage 快照日志。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DataReportParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 是否把本次占用写入 usage 日志；默认 false，读取不产生写盘副作用。
    #[serde(default, skip_serializing_if = "is_false")]
    pub record_usage: bool,
}

/// `data.cleanup` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WorkspaceCleanupParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识；`target=all` 时忽略。
    #[serde(default)]
    pub plugin_id: Option<PluginId>,
    /// 清理目标。
    pub target: WorkspaceCleanupTarget,
}

/// `window.set_always_on_top` 请求：设置当前宿主窗口是否置顶。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WindowAlwaysOnTopParams {
    /// 是否置顶。
    pub always_on_top: bool,
}

/// 窗口缩放方向：对应窗口的四边与四角。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum WindowResizeDirection {
    /// 上边。
    North,
    /// 下边。
    South,
    /// 右边。
    East,
    /// 左边。
    West,
    /// 右上角。
    NorthEast,
    /// 左上角。
    NorthWest,
    /// 右下角。
    SouthEast,
    /// 左下角。
    SouthWest,
}

/// `window.start_resize_dragging` 请求：由页面自绘热区发起窗口缩放。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WindowStartResizeDraggingParams {
    /// 缩放方向。
    pub direction: WindowResizeDirection,
}

/// `plugin.update` 请求：只处理传入的可选字段，未传字段保持不变。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PluginUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否已添加到工作区；不传表示不改。
    #[serde(default, alias = "favorited")]
    pub added: Option<bool>,
    /// 是否启用；不传表示不改。
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 是否开启源码变化自动重载；不传表示不改。
    #[serde(default)]
    pub auto_reload: Option<bool>,
    /// 导航栏用户覆盖值；不传表示不改。
    #[serde(default)]
    pub navbar: Option<bool>,
    /// 默认运行形态；不传表示不改。
    #[serde(default)]
    pub default_mode: Option<PluginMode>,
    /// 为 `true` 时清空默认形态覆盖。
    #[serde(default)]
    pub clear_default_mode: Option<bool>,
}

/// 只携带工作区与插件标识的请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginScopedParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
}

/// `plugin.run` 请求：按目标形态启动、聚焦或切换插件实例；缺省按默认形态。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PluginRunParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 目标运行形态；缺省沿用当前形态或插件默认形态。
    #[serde(default)]
    pub mode: Option<PluginMode>,
}

/// `plugin.restart` 请求：按当前或指定形态彻底重启插件实例。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PluginRestartParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 重启后的目标运行形态；缺省沿用当前形态。
    #[serde(default)]
    pub mode: Option<PluginMode>,
}

/// `detail.open` 请求：打开插件详情、分屏预设编辑或说明书独立窗口。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct DetailOpenParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 详情类型：插件详情、分屏预设编辑或说明书。
    pub kind: DetailKind,
    /// 目标标识：插件标识、预设短 ID、主题或 UI 标识；新建预设为空字符串。
    #[serde(default)]
    pub target_id: String,
    /// 目标显示名称；后端与工作区名拼成窗口标题。
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
}

/// `window.open_control_settings` 请求：打开控制中心并定位到工作区页面。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct ControlSettingsOpenParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识；缺省只定位页面，不聚焦插件。
    #[serde(default)]
    pub plugin_id: Option<PluginId>,
    /// 目标分屏预设短 ID；缺省只定位页面，不聚焦预设。
    #[serde(default)]
    pub preset_id: Option<crate::contract::PresetId>,
    /// 目标页面标识；缺省定位工作区偏好页。
    #[serde(default)]
    pub panel: Option<String>,
}

/// `plugin.clone` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginCloneParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 源插件标识。
    pub plugin_id: PluginId,
    /// 是否连同存储数据一起复制；默认不复制。
    #[serde(default, skip_serializing_if = "is_false")]
    pub copy_data: bool,
}

/// `plugin.window.devtools` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginWindowDevtoolsParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否打开开发者工具。
    pub open: bool,
}

/// `import.prepare` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ImportPrepareParams {
    /// 上传暂存会话编号。
    pub staging_id: String,
}

/// `import.commit` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct ImportCommitParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 要导入的暂存会话编号列表。
    pub staging_ids: Vec<String>,
    /// 单 HTML 导入的二次命名覆写列表；仅对 `kind = html` 的单候选会话生效。
    #[serde(default)]
    pub overrides: Option<Vec<ImportStagingOverride>>,
}

/// 单 HTML 导入的二次命名覆写：用户敲定标题与落盘插件目录名。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct ImportStagingOverride {
    /// 目标暂存会话编号。
    pub staging_id: String,
    /// 最终插件目录名；由 Rust 清洗、校验与重名追号。
    #[serde(default)]
    pub plugin_name: Option<String>,
    /// 写回 HTML 元数据的最终标题。
    #[serde(default)]
    pub title: Option<String>,
}

/// `import.from_paths` 请求：原生选择器返回的本地文件或目录路径列表。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ImportFromPathsParams {
    /// 本地路径列表；每个路径可以是目录、`.zip` 文件或 `.html`/`.htm` 文件。
    pub paths: Vec<String>,
}

/// `plugin.config.save` 请求：覆盖保存插件用户配置。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginConfigSaveParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 用户配置值。
    pub config: PluginConfig,
}

/// 区分可空字符串字段的三种状态：缺省不修改、`null` 清空、字符串设置。
pub(super) fn deserialize_nullable_string<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

/// `plugin.window.update` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PluginWindowUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否置顶。
    #[serde(default)]
    pub always_on_top: Option<bool>,
    /// 是否鼠标穿透。
    #[serde(default)]
    pub click_through: Option<bool>,
    /// 是否显示系统原生标题栏与边框。
    #[serde(default)]
    pub titlebar: Option<bool>,
    /// Webview 背景是否透明。
    #[serde(default)]
    pub transparent: Option<bool>,
    /// 是否在系统任务栏显示。
    #[serde(default)]
    pub show_in_taskbar: Option<bool>,
}
