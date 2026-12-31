//! 宿主事件契约：事件名、调用面（business / ui）、摘要、入参与出参类型名，以及带标签的请求枚举。
//!
//! 事件名与类型只在 `HostRequest` 的 serde rename、`HOST_EVENTS` 表里各写一次，两边由单元测试比对；
//! 分发层对 `HostRequest` 做穷尽 match，漏事件或参数类型不匹配都在编译期暴露；
//! typegen 依据 `HOST_EVENTS` 生成前端的 `HostEventMap`。

use serde::Deserialize;
use ts_rs::TS;

use super::params::{
    BackupCleanupParams, BackupDeleteParams, BackupListParams, BackupRestoreParams,
    CacheCleanParams, CacheListParams, ControlSettingsOpenParams, DataReportParams,
    DataResidualsParams, DetailOpenParams, DialogNativeAlertParams, DialogPickDirectoryParams,
    DialogPickFilesParams, DialogResolveParams, DockSaveParams, ImportCommitParams,
    ImportFromPathsParams, ImportPrepareParams, LauncherAddParams, LauncherIdParams,
    LauncherLaunchParams, LauncherUpdateParams, LogCleanupParams, LogExportParams, LogListParams,
    LogOpenDirParams, PermissionListParams, PermissionPathParams, PermissionSaveParams,
    PluginCloneParams, PluginConfigSaveParams, PluginInstanceListParams, PluginListParams,
    PluginRestartParams, PluginRunParams, PluginScopedParams, PluginUpdateParams,
    PluginWindowDevtoolsParams, PluginWindowUpdateParams, PresetListParams, PresetRunParams,
    PresetSaveParams, PresetSlotParams, PresetTargetParams, SettingsUpdateParams, SourceIdParams,
    SourceListParams, SourceRegisterParams, SourceRenameParams, SystemAutostartSetParams,
    ThemeCloneParams, ThemeContextUpdateParams, ThemeDeleteParams, ThemeDetailParams,
    ThemeListParams, ThemeScheduleSaveParams, ThemeSelectParams, TrashEntryParams, TrashListParams,
    TrashSoftDeleteParams, UiDetailParams, UiListParams, UiSelectParams, WallpaperDisplayParams,
    WallpaperListParams, WallpaperUpdateParams, WindowAlwaysOnTopParams, WindowDevtoolsOpenParams,
    WindowStartResizeDraggingParams, WorkspaceCleanupParams, WorkspaceCloseParams,
    WorkspaceCreateParams, WorkspaceFileListParams, WorkspaceFileOpenParams,
    WorkspaceFileOpenWithParams, WorkspaceFileReadParams, WorkspaceFileSearchParams,
    WorkspaceIdParams, WorkspaceListParams, WorkspacePathCheckParams, WorkspacePathParams,
    WorkspaceReorderParams, WorkspaceTabTargetParams, WorkspaceTabsCloseAllParams,
    WorkspaceTabsReorderParams, WorkspaceUpdateParams,
};

/// 事件调用面：business 为无 UI 可调用的产品能力，ui 为宿主窗口专属动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostEventSurface {
    /// 产品能力，CLI / DeepLink / AI 只能调用这一面。
    Business,
    /// 宿主窗口专属动作：窗口按钮、弹窗、导航与标签页。
    Ui,
}

impl HostEventSurface {
    /// 生成物与文档使用的面名称。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Business => "business",
            Self::Ui => "ui",
        }
    }
}

/// 单条宿主事件声明。
pub struct HostEventSpec {
    /// wire 事件名，固定 `<域>.<动作>`。
    pub name: &'static str,
    /// 调用面。
    pub surface: HostEventSurface,
    /// 一句话用途摘要。
    pub summary: &'static str,
    /// 入参类型名：Rust 参数结构体短名，无参事件为 `NoParams`。
    pub data_type: &'static str,
    /// 出参类型名：Rust 结果结构体短名。
    pub result_type: &'static str,
}

/// 无入参事件的空参数对象；请求方传 `{}`。
#[derive(Debug, Clone, Copy, Default, Deserialize, serde::Serialize, TS)]
#[ts(export)]
pub struct NoParams {}

/// 宿主事件总表：事件注册、分发校验、typegen 与文档摘要的唯一来源。
pub const HOST_EVENTS: &[HostEventSpec] = &[
    HostEventSpec {
        name: "workspace.list",
        surface: HostEventSurface::Business,
        summary: "列出全部已登记工作区",
        data_type: "WorkspaceListParams",
        result_type: "WorkspaceListResult",
    },
    HostEventSpec {
        name: "workspace.get",
        surface: HostEventSurface::Business,
        summary: "读取单个工作区",
        data_type: "WorkspaceIdParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.check_path",
        surface: HostEventSurface::Business,
        summary: "检查目录是否可用于登记工作区",
        data_type: "WorkspacePathCheckParams",
        result_type: "WorkspacePathCheckResult",
    },
    HostEventSpec {
        name: "workspace.create",
        surface: HostEventSurface::Business,
        summary: "登记或创建新工作区",
        data_type: "WorkspaceCreateParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.update",
        surface: HostEventSurface::Business,
        summary: "更新工作区名称与偏好",
        data_type: "WorkspaceUpdateParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.delete",
        surface: HostEventSurface::Business,
        summary: "注销工作区登记并回收短 ID",
        data_type: "WorkspaceIdParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "workspace.open",
        surface: HostEventSurface::Business,
        summary: "打开工作区运行时",
        data_type: "WorkspaceIdParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.close",
        surface: HostEventSurface::Business,
        summary: "关闭工作区运行时",
        data_type: "WorkspaceCloseParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.move",
        surface: HostEventSurface::Business,
        summary: "移动工作区目录",
        data_type: "WorkspacePathParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.relocate",
        surface: HostEventSurface::Business,
        summary: "重新定位工作区目录",
        data_type: "WorkspacePathParams",
        result_type: "WorkspaceResult",
    },
    HostEventSpec {
        name: "workspace.reorder",
        surface: HostEventSurface::Business,
        summary: "调整工作区列表顺序",
        data_type: "WorkspaceReorderParams",
        result_type: "WorkspaceCollectionResult",
    },
    HostEventSpec {
        name: "workspace.open_dir",
        surface: HostEventSurface::Business,
        summary: "用已选程序打开工作区目录",
        data_type: "WorkspaceIdParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "file.list",
        surface: HostEventSurface::Business,
        summary: "列出工作区目录内容（文件列表）",
        data_type: "WorkspaceFileListParams",
        result_type: "WorkspaceFileListResult",
    },
    HostEventSpec {
        name: "file.read",
        surface: HostEventSurface::Business,
        summary: "读取工作区文件只读预览",
        data_type: "WorkspaceFileReadParams",
        result_type: "WorkspaceFilePreviewResult",
    },
    HostEventSpec {
        name: "file.search",
        surface: HostEventSurface::Business,
        summary: "搜索工作区文件名与文本内容",
        data_type: "WorkspaceFileSearchParams",
        result_type: "WorkspaceFileSearchResult",
    },
    HostEventSpec {
        name: "file.open",
        surface: HostEventSurface::Business,
        summary: "由 Rust 解析文件处理器并打开文件标签页",
        data_type: "WorkspaceFileOpenParams",
        result_type: "WorkspaceTabsResult",
    },
    HostEventSpec {
        name: "file.open_with",
        surface: HostEventSurface::Business,
        summary: "用指定启动器或系统默认程序打开工作区文件",
        data_type: "WorkspaceFileOpenWithParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "view.open_preview",
        surface: HostEventSurface::Ui,
        summary: "在独立预览窗口打开工作区文件",
        data_type: "WorkspaceFileOpenParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "file.reveal",
        surface: HostEventSurface::Business,
        summary: "在系统文件管理器中显示并选中工作区文件",
        data_type: "WorkspaceFileOpenParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "tab.list",
        surface: HostEventSurface::Ui,
        summary: "读取工作区标签页列表与激活项",
        data_type: "WorkspaceIdParams",
        result_type: "WorkspaceTabsResult",
    },
    HostEventSpec {
        name: "tab.activate",
        surface: HostEventSurface::Ui,
        summary: "激活工作区指定标签页",
        data_type: "WorkspaceTabTargetParams",
        result_type: "WorkspaceTabsResult",
    },
    HostEventSpec {
        name: "tab.close",
        surface: HostEventSurface::Ui,
        summary: "关闭工作区指定标签页",
        data_type: "WorkspaceTabTargetParams",
        result_type: "WorkspaceTabsResult",
    },
    HostEventSpec {
        name: "tab.close_all",
        surface: HostEventSurface::Ui,
        summary: "关闭工作区全部标签页",
        data_type: "WorkspaceTabsCloseAllParams",
        result_type: "WorkspaceTabsResult",
    },
    HostEventSpec {
        name: "tab.reorder",
        surface: HostEventSurface::Ui,
        summary: "调整工作区标签页顺序",
        data_type: "WorkspaceTabsReorderParams",
        result_type: "WorkspaceTabsResult",
    },
    HostEventSpec {
        name: "data.report",
        surface: HostEventSurface::Business,
        summary: "统计工作区数据占用",
        data_type: "DataReportParams",
        result_type: "DataReportResult",
    },
    HostEventSpec {
        name: "data.residuals",
        surface: HostEventSurface::Business,
        summary: "扫描残留数据与残留备份",
        data_type: "DataResidualsParams",
        result_type: "DataResidualsResult",
    },
    HostEventSpec {
        name: "data.cleanup",
        surface: HostEventSurface::Business,
        summary: "清理插件配置、数据、授权或全部残留",
        data_type: "WorkspaceCleanupParams",
        result_type: "DataCleanupResult",
    },
    HostEventSpec {
        name: "data.clear_site_data",
        surface: HostEventSurface::Business,
        summary: "清除 Weblet 站点数据",
        data_type: "PluginScopedParams",
        result_type: "DataClearSiteDataResult",
    },
    HostEventSpec {
        name: "system.get_autostart",
        surface: HostEventSurface::Business,
        summary: "读取开机自启状态",
        data_type: "NoParams",
        result_type: "AutostartResult",
    },
    HostEventSpec {
        name: "system.set_autostart",
        surface: HostEventSurface::Business,
        summary: "设置开机自启",
        data_type: "SystemAutostartSetParams",
        result_type: "AutostartResult",
    },
    HostEventSpec {
        name: "system.get_proxy",
        surface: HostEventSurface::Business,
        summary: "读取当前系统手动代理",
        data_type: "NoParams",
        result_type: "SystemProxyResult",
    },
    HostEventSpec {
        name: "view.open_detail",
        surface: HostEventSurface::Ui,
        summary: "打开插件详情、分屏预设编辑或说明书独立窗口",
        data_type: "DetailOpenParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "launcher.list",
        surface: HostEventSurface::Business,
        summary: "列出内置、系统扫描与手动添加的启动器",
        data_type: "NoParams",
        result_type: "LauncherListResult",
    },
    HostEventSpec {
        name: "launcher.scan",
        surface: HostEventSurface::Business,
        summary: "重新扫描系统已安装应用",
        data_type: "NoParams",
        result_type: "LauncherListResult",
    },
    HostEventSpec {
        name: "launcher.launch",
        surface: HostEventSurface::Business,
        summary: "直接启动程序启动器",
        data_type: "LauncherLaunchParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "launcher.unhide",
        surface: HostEventSurface::Business,
        summary: "取消隐藏程序启动器",
        data_type: "LauncherIdParams",
        result_type: "RemovedResult",
    },
    HostEventSpec {
        name: "launcher.add",
        surface: HostEventSurface::Business,
        summary: "手动添加启动器",
        data_type: "LauncherAddParams",
        result_type: "LauncherResult",
    },
    HostEventSpec {
        name: "launcher.update",
        surface: HostEventSurface::Business,
        summary: "更新启动器名称、图标、参数与能力",
        data_type: "LauncherUpdateParams",
        result_type: "LauncherResult",
    },
    HostEventSpec {
        name: "launcher.delete",
        surface: HostEventSurface::Business,
        summary: "删除手动或扫描到的启动器",
        data_type: "LauncherIdParams",
        result_type: "RemovedResult",
    },
    HostEventSpec {
        name: "log.list",
        surface: HostEventSurface::Business,
        summary: "分页查询日志",
        data_type: "LogListParams",
        result_type: "LogQueryResult",
    },
    HostEventSpec {
        name: "log.filters",
        surface: HostEventSurface::Business,
        summary: "读取日志筛选选项",
        data_type: "NoParams",
        result_type: "LogFilterOptionsResult",
    },
    HostEventSpec {
        name: "log.export",
        surface: HostEventSurface::Business,
        summary: "导出筛选后的日志",
        data_type: "LogExportParams",
        result_type: "LogExportResult",
    },
    HostEventSpec {
        name: "log.reveal",
        surface: HostEventSurface::Business,
        summary: "打开日志存储目录或导出目录",
        data_type: "LogOpenDirParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "log.cleanup",
        surface: HostEventSurface::Business,
        summary: "清理过期日志",
        data_type: "LogCleanupParams",
        result_type: "LogCleanupResult",
    },
    HostEventSpec {
        name: "cache.list",
        surface: HostEventSurface::Business,
        summary: "扫描全局缓存",
        data_type: "CacheListParams",
        result_type: "CacheListView",
    },
    HostEventSpec {
        name: "cache.clean",
        surface: HostEventSurface::Business,
        summary: "清理指定缓存",
        data_type: "CacheCleanParams",
        result_type: "CacheCleanResult",
    },
    HostEventSpec {
        name: "settings.get",
        surface: HostEventSurface::Business,
        summary: "读取全局设置",
        data_type: "NoParams",
        result_type: "SettingsResult",
    },
    HostEventSpec {
        name: "settings.update",
        surface: HostEventSurface::Business,
        summary: "更新全局设置",
        data_type: "SettingsUpdateParams",
        result_type: "SettingsResult",
    },
    HostEventSpec {
        name: "interface.select",
        surface: HostEventSurface::Business,
        summary: "切换当前 UI 并重载窗口",
        data_type: "UiSelectParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "view.open_control_settings",
        surface: HostEventSurface::Ui,
        summary: "打开控制中心并定位到工作区设置页面",
        data_type: "ControlSettingsOpenParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "view.open_workshop",
        surface: HostEventSurface::Ui,
        summary: "打开控制中心并定位到 CogX 工坊首页",
        data_type: "NoParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.open_devtools",
        surface: HostEventSurface::Ui,
        summary: "打开指定或当前窗口的开发者工具",
        data_type: "WindowDevtoolsOpenParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.minimize",
        surface: HostEventSurface::Ui,
        summary: "最小化当前宿主窗口",
        data_type: "NoParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.toggle_maximize",
        surface: HostEventSurface::Ui,
        summary: "切换当前宿主窗口最大化状态",
        data_type: "NoParams",
        result_type: "WindowStateResult",
    },
    HostEventSpec {
        name: "window.close",
        surface: HostEventSurface::Ui,
        summary: "关闭当前宿主窗口",
        data_type: "NoParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.start_dragging",
        surface: HostEventSurface::Ui,
        summary: "开始拖动当前宿主窗口",
        data_type: "NoParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.start_resize_dragging",
        surface: HostEventSurface::Ui,
        summary: "开始缩放当前宿主窗口",
        data_type: "WindowStartResizeDraggingParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.set_always_on_top",
        surface: HostEventSurface::Ui,
        summary: "设置当前宿主窗口置顶状态",
        data_type: "WindowAlwaysOnTopParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "window.get_state",
        surface: HostEventSurface::Ui,
        summary: "读取当前宿主窗口状态与平台",
        data_type: "NoParams",
        result_type: "WindowStateResult",
    },
    HostEventSpec {
        name: "theme.list",
        surface: HostEventSurface::Business,
        summary: "列出可用主题",
        data_type: "ThemeListParams",
        result_type: "ThemeListResult",
    },
    HostEventSpec {
        name: "theme.get",
        surface: HostEventSurface::Business,
        summary: "读取主题详情与说明书",
        data_type: "ThemeDetailParams",
        result_type: "ThemeDetailView",
    },
    HostEventSpec {
        name: "theme.select",
        surface: HostEventSurface::Business,
        summary: "切换全局或工作区主题",
        data_type: "ThemeSelectParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "theme.save_schedule",
        surface: HostEventSurface::Business,
        summary: "保存主题时间表",
        data_type: "ThemeScheduleSaveParams",
        result_type: "ThemeScheduleResult",
    },
    HostEventSpec {
        name: "theme.clone",
        surface: HostEventSurface::Business,
        summary: "克隆主题",
        data_type: "ThemeCloneParams",
        result_type: "ThemeResult",
    },
    HostEventSpec {
        name: "theme.delete",
        surface: HostEventSurface::Business,
        summary: "删除主题",
        data_type: "ThemeDeleteParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "view.theme_context",
        surface: HostEventSurface::Ui,
        summary: "上报控制中心当前域与工作区上下文",
        data_type: "ThemeContextUpdateParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "interface.list",
        surface: HostEventSurface::Business,
        summary: "列出可用 UI",
        data_type: "UiListParams",
        result_type: "UiListResult",
    },
    HostEventSpec {
        name: "interface.get",
        surface: HostEventSurface::Business,
        summary: "读取 UI 详情",
        data_type: "UiDetailParams",
        result_type: "UiDetailView",
    },
    HostEventSpec {
        name: "source.list",
        surface: HostEventSurface::Business,
        summary: "列出挂载源",
        data_type: "SourceListParams",
        result_type: "MountSourceListResult",
    },
    HostEventSpec {
        name: "source.register",
        surface: HostEventSurface::Business,
        summary: "登记本地挂载源",
        data_type: "SourceRegisterParams",
        result_type: "MountSourceResult",
    },
    HostEventSpec {
        name: "source.scan",
        surface: HostEventSurface::Business,
        summary: "重新扫描挂载源",
        data_type: "SourceIdParams",
        result_type: "MountSourceResult",
    },
    HostEventSpec {
        name: "source.rename",
        surface: HostEventSurface::Business,
        summary: "重命名挂载源",
        data_type: "SourceRenameParams",
        result_type: "MountSourceResult",
    },
    HostEventSpec {
        name: "source.reveal",
        surface: HostEventSurface::Business,
        summary: "在系统文件管理器中打开挂载源目录",
        data_type: "SourceIdParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "source.remove",
        surface: HostEventSurface::Business,
        summary: "移除挂载源",
        data_type: "SourceIdParams",
        result_type: "RemovedResult",
    },
    HostEventSpec {
        name: "helper.docs",
        surface: HostEventSurface::Business,
        summary: "读取 AI 助手内置文档",
        data_type: "NoParams",
        result_type: "HelperDocsResult",
    },
    HostEventSpec {
        name: "helper.copy_prompt",
        surface: HostEventSurface::Business,
        summary: "合并 AI 助手文档与工作区路径并复制到剪贴板",
        data_type: "NoParams",
        result_type: "HelperCopyResult",
    },
    HostEventSpec {
        name: "dialog.pick_directory",
        surface: HostEventSurface::Ui,
        summary: "打开目录选择器",
        data_type: "DialogPickDirectoryParams",
        result_type: "DialogPickDirectoryResult",
    },
    HostEventSpec {
        name: "dialog.pick_files",
        surface: HostEventSurface::Ui,
        summary: "打开文件选择器",
        data_type: "DialogPickFilesParams",
        result_type: "DialogPickFilesResult",
    },
    HostEventSpec {
        name: "dialog.alert",
        surface: HostEventSurface::Ui,
        summary: "弹出系统原生提示",
        data_type: "DialogNativeAlertParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "dialog.resolve",
        surface: HostEventSurface::Ui,
        summary: "统一处理各类弹窗回执",
        data_type: "DialogResolveParams",
        result_type: "ResolvedResult",
    },
    HostEventSpec {
        name: "plugin.list",
        surface: HostEventSurface::Business,
        summary: "列出工作区插件资源",
        data_type: "PluginListParams",
        result_type: "PluginListResult",
    },
    HostEventSpec {
        name: "plugin.get",
        surface: HostEventSurface::Business,
        summary: "读取插件资源与说明书",
        data_type: "PluginScopedParams",
        result_type: "PluginDetailView",
    },
    HostEventSpec {
        name: "plugin.update",
        surface: HostEventSurface::Business,
        summary: "合并更新插件登记项",
        data_type: "PluginUpdateParams",
        result_type: "PluginResult",
    },
    HostEventSpec {
        name: "plugin.get_config",
        surface: HostEventSurface::Business,
        summary: "读取插件配置生效值与 schema",
        data_type: "PluginScopedParams",
        result_type: "PluginConfigResult",
    },
    HostEventSpec {
        name: "plugin.save_config",
        surface: HostEventSurface::Business,
        summary: "保存插件配置",
        data_type: "PluginConfigSaveParams",
        result_type: "PluginConfigResult",
    },
    HostEventSpec {
        name: "plugin.run",
        surface: HostEventSurface::Business,
        summary: "按目标模式运行、聚焦或切换插件",
        data_type: "PluginRunParams",
        result_type: "PluginResult",
    },
    HostEventSpec {
        name: "plugin.close",
        surface: HostEventSurface::Business,
        summary: "关闭插件实例",
        data_type: "PluginScopedParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "plugin.restart",
        surface: HostEventSurface::Business,
        summary: "按当前或指定形态彻底重启插件实例",
        data_type: "PluginRestartParams",
        result_type: "PluginResult",
    },
    HostEventSpec {
        name: "plugin.delete",
        surface: HostEventSurface::Business,
        summary: "删除私有插件源码",
        data_type: "PluginScopedParams",
        result_type: "RemovedResult",
    },
    HostEventSpec {
        name: "plugin.clone",
        surface: HostEventSurface::Business,
        summary: "克隆插件为新的私有插件",
        data_type: "PluginCloneParams",
        result_type: "PluginResult",
    },
    HostEventSpec {
        name: "plugin.reveal",
        surface: HostEventSurface::Business,
        summary: "在系统文件管理器中打开插件源码目录",
        data_type: "PluginScopedParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "instance.list",
        surface: HostEventSurface::Business,
        summary: "列出运行中插件实例快照",
        data_type: "PluginInstanceListParams",
        result_type: "PluginInstanceListResult",
    },
    HostEventSpec {
        name: "instance.get_window",
        surface: HostEventSurface::Business,
        summary: "读取插件 Solo 窗口外观设置",
        data_type: "PluginScopedParams",
        result_type: "PluginWindowResult",
    },
    HostEventSpec {
        name: "instance.set_window",
        surface: HostEventSurface::Business,
        summary: "更新插件 Solo 窗口外观设置",
        data_type: "PluginWindowUpdateParams",
        result_type: "PluginWindowResult",
    },
    HostEventSpec {
        name: "instance.center",
        surface: HostEventSurface::Business,
        summary: "把插件窗口居中",
        data_type: "PluginScopedParams",
        result_type: "PluginInstanceResult",
    },
    HostEventSpec {
        name: "instance.devtools",
        surface: HostEventSurface::Business,
        summary: "开关插件窗口开发者工具",
        data_type: "PluginWindowDevtoolsParams",
        result_type: "PluginInstanceResult",
    },
    HostEventSpec {
        name: "import.prepare",
        surface: HostEventSurface::Business,
        summary: "展开暂存源码并扫描候选资源",
        data_type: "ImportPrepareParams",
        result_type: "ImportPrepareResult",
    },
    HostEventSpec {
        name: "import.commit",
        surface: HostEventSurface::Business,
        summary: "把候选资源导入工作区",
        data_type: "ImportCommitParams",
        result_type: "ImportCommitResult",
    },
    HostEventSpec {
        name: "import.from_paths",
        surface: HostEventSurface::Business,
        summary: "从本地路径创建导入暂存会话",
        data_type: "ImportFromPathsParams",
        result_type: "ImportFromPathsResult",
    },
    HostEventSpec {
        name: "import.from_clipboard",
        surface: HostEventSurface::Business,
        summary: "读取系统剪贴板内容供源码导入",
        data_type: "NoParams",
        result_type: "ImportClipboardResult",
    },
    HostEventSpec {
        name: "backup.list",
        surface: HostEventSurface::Business,
        summary: "列出插件或主题备份",
        data_type: "BackupListParams",
        result_type: "BackupListResult",
    },
    HostEventSpec {
        name: "backup.restore",
        surface: HostEventSurface::Business,
        summary: "恢复指定备份快照",
        data_type: "BackupRestoreParams",
        result_type: "BackupRestoreResult",
    },
    HostEventSpec {
        name: "backup.delete",
        surface: HostEventSurface::Business,
        summary: "删除单份源码备份快照",
        data_type: "BackupDeleteParams",
        result_type: "BackupDeleteResult",
    },
    HostEventSpec {
        name: "backup.cleanup",
        surface: HostEventSurface::Business,
        summary: "按保留条数或天数清理备份",
        data_type: "BackupCleanupParams",
        result_type: "BackupCleanupResult",
    },
    HostEventSpec {
        name: "preset.list",
        surface: HostEventSurface::Business,
        summary: "列出分屏预设",
        data_type: "PresetListParams",
        result_type: "PresetListResult",
    },
    HostEventSpec {
        name: "preset.get",
        surface: HostEventSurface::Business,
        summary: "读取单个分屏预设",
        data_type: "PresetTargetParams",
        result_type: "PresetResult",
    },
    HostEventSpec {
        name: "preset.save",
        surface: HostEventSurface::Business,
        summary: "保存分屏预设",
        data_type: "PresetSaveParams",
        result_type: "PresetResult",
    },
    HostEventSpec {
        name: "preset.delete",
        surface: HostEventSurface::Business,
        summary: "删除分屏预设",
        data_type: "PresetTargetParams",
        result_type: "RemovedResult",
    },
    HostEventSpec {
        name: "preset.run",
        surface: HostEventSurface::Business,
        summary: "按目标模式运行分屏预设",
        data_type: "PresetRunParams",
        result_type: "PresetResult",
    },
    HostEventSpec {
        name: "preset.close",
        surface: HostEventSurface::Business,
        summary: "关闭分屏预设",
        data_type: "PresetTargetParams",
        result_type: "PresetResult",
    },
    HostEventSpec {
        name: "preset.reopen",
        surface: HostEventSurface::Business,
        summary: "重新打开分屏预设槽位中的插件",
        data_type: "PresetSlotParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "dock.get",
        surface: HostEventSurface::Business,
        summary: "读取程序坞配置",
        data_type: "WorkspaceIdParams",
        result_type: "DockResult",
    },
    HostEventSpec {
        name: "dock.save",
        surface: HostEventSurface::Business,
        summary: "保存程序坞配置",
        data_type: "DockSaveParams",
        result_type: "DockResult",
    },
    HostEventSpec {
        name: "wallpaper.list",
        surface: HostEventSurface::Business,
        summary: "列出全局显示器壁纸槽位",
        data_type: "WallpaperListParams",
        result_type: "WallpaperListResult",
    },
    HostEventSpec {
        name: "wallpaper.update",
        surface: HostEventSurface::Business,
        summary: "保存显示器槽位选中的目标",
        data_type: "WallpaperUpdateParams",
        result_type: "WallpaperListResult",
    },
    HostEventSpec {
        name: "wallpaper.start",
        surface: HostEventSurface::Business,
        summary: "在指定显示器启动壁纸",
        data_type: "WallpaperDisplayParams",
        result_type: "WallpaperListResult",
    },
    HostEventSpec {
        name: "wallpaper.stop",
        surface: HostEventSurface::Business,
        summary: "停止指定显示器的壁纸",
        data_type: "WallpaperDisplayParams",
        result_type: "WallpaperListResult",
    },
    HostEventSpec {
        name: "permission.list",
        surface: HostEventSurface::Business,
        summary: "列出工作区全部授权记录",
        data_type: "PermissionListParams",
        result_type: "PermissionListResult",
    },
    HostEventSpec {
        name: "permission.get",
        surface: HostEventSurface::Business,
        summary: "读取单个插件授权记录",
        data_type: "PluginScopedParams",
        result_type: "PermissionRecordResult",
    },
    HostEventSpec {
        name: "permission.entries",
        surface: HostEventSurface::Business,
        summary: "列出授权文件树的目录与文件",
        data_type: "PermissionPathParams",
        result_type: "PermissionEntriesResult",
    },
    HostEventSpec {
        name: "view.open_permission",
        surface: HostEventSurface::Ui,
        summary: "打开独立授权弹窗",
        data_type: "PluginScopedParams",
        result_type: "OkResult",
    },
    HostEventSpec {
        name: "permission.save",
        surface: HostEventSurface::Business,
        summary: "保存完整授权记录",
        data_type: "PermissionSaveParams",
        result_type: "PermissionRecordResult",
    },
    HostEventSpec {
        name: "trash.list",
        surface: HostEventSurface::Business,
        summary: "列出回收站条目",
        data_type: "TrashListParams",
        result_type: "TrashListView",
    },
    HostEventSpec {
        name: "trash.delete",
        surface: HostEventSurface::Business,
        summary: "把工作区文件移入回收站",
        data_type: "TrashSoftDeleteParams",
        result_type: "TrashEntryResult",
    },
    HostEventSpec {
        name: "trash.restore",
        surface: HostEventSurface::Business,
        summary: "从回收站恢复条目",
        data_type: "TrashEntryParams",
        result_type: "TrashEntryResult",
    },
    HostEventSpec {
        name: "trash.purge",
        surface: HostEventSurface::Business,
        summary: "彻底删除回收站条目",
        data_type: "TrashEntryParams",
        result_type: "RemovedResult",
    },
    HostEventSpec {
        name: "trash.empty",
        surface: HostEventSurface::Business,
        summary: "清空回收站",
        data_type: "WorkspaceIdParams",
        result_type: "TrashEmptyResult",
    },
];

/// 按事件名查声明。
pub fn host_event(name: &str) -> Option<&'static HostEventSpec> {
    HOST_EVENTS.iter().find(|item| item.name == name)
}

/// 判断事件名是否属于宿主事件表。
pub fn is_host_event(name: &str) -> bool {
    host_event(name).is_some()
}

/// 宿主事件请求：wire 形如 `{ "event": "workspace.create", "data": { ... } }`。
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum HostRequest {
    /// `workspace.list`
    #[serde(rename = "workspace.list")]
    WorkspaceList(WorkspaceListParams),
    /// `workspace.get`
    #[serde(rename = "workspace.get")]
    WorkspaceGet(WorkspaceIdParams),
    /// `workspace.check_path`
    #[serde(rename = "workspace.check_path")]
    WorkspaceCheckPath(WorkspacePathCheckParams),
    /// `workspace.create`
    #[serde(rename = "workspace.create")]
    WorkspaceCreate(WorkspaceCreateParams),
    /// `workspace.update`
    #[serde(rename = "workspace.update")]
    WorkspaceUpdate(WorkspaceUpdateParams),
    /// `workspace.delete`
    #[serde(rename = "workspace.delete")]
    WorkspaceDelete(WorkspaceIdParams),
    /// `workspace.open`
    #[serde(rename = "workspace.open")]
    WorkspaceOpen(WorkspaceIdParams),
    /// `workspace.close`
    #[serde(rename = "workspace.close")]
    WorkspaceClose(WorkspaceCloseParams),
    /// `workspace.move`
    #[serde(rename = "workspace.move")]
    WorkspaceMove(WorkspacePathParams),
    /// `workspace.relocate`
    #[serde(rename = "workspace.relocate")]
    WorkspaceRelocate(WorkspacePathParams),
    /// `workspace.reorder`
    #[serde(rename = "workspace.reorder")]
    WorkspaceReorder(WorkspaceReorderParams),
    /// `workspace.open_dir`
    #[serde(rename = "workspace.open_dir")]
    WorkspaceOpenDir(WorkspaceIdParams),
    /// `file.list`
    #[serde(rename = "file.list")]
    FileList(WorkspaceFileListParams),
    /// `file.read`
    #[serde(rename = "file.read")]
    FileRead(WorkspaceFileReadParams),
    /// `file.search`
    #[serde(rename = "file.search")]
    FileSearch(WorkspaceFileSearchParams),
    /// `file.open`
    #[serde(rename = "file.open")]
    FileOpen(WorkspaceFileOpenParams),
    /// `file.open_with`
    #[serde(rename = "file.open_with")]
    FileOpenWith(WorkspaceFileOpenWithParams),
    /// `view.open_preview`
    #[serde(rename = "view.open_preview")]
    ViewOpenPreview(WorkspaceFileOpenParams),
    /// `file.reveal`
    #[serde(rename = "file.reveal")]
    FileReveal(WorkspaceFileOpenParams),
    /// `tab.list`
    #[serde(rename = "tab.list")]
    TabList(WorkspaceIdParams),
    /// `tab.activate`
    #[serde(rename = "tab.activate")]
    TabActivate(WorkspaceTabTargetParams),
    /// `tab.close`
    #[serde(rename = "tab.close")]
    TabClose(WorkspaceTabTargetParams),
    /// `tab.close_all`
    #[serde(rename = "tab.close_all")]
    TabCloseAll(WorkspaceTabsCloseAllParams),
    /// `tab.reorder`
    #[serde(rename = "tab.reorder")]
    TabReorder(WorkspaceTabsReorderParams),
    /// `data.report`
    #[serde(rename = "data.report")]
    DataReport(DataReportParams),
    /// `data.residuals`
    #[serde(rename = "data.residuals")]
    DataResiduals(DataResidualsParams),
    /// `data.cleanup`
    #[serde(rename = "data.cleanup")]
    DataCleanup(WorkspaceCleanupParams),
    /// `data.clear_site_data`
    #[serde(rename = "data.clear_site_data")]
    DataClearSiteData(PluginScopedParams),
    /// `system.get_autostart`
    #[serde(rename = "system.get_autostart")]
    SystemGetAutostart(NoParams),
    /// `system.set_autostart`
    #[serde(rename = "system.set_autostart")]
    SystemSetAutostart(SystemAutostartSetParams),
    /// `system.get_proxy`
    #[serde(rename = "system.get_proxy")]
    SystemGetProxy(NoParams),
    /// `view.open_detail`
    #[serde(rename = "view.open_detail")]
    ViewOpenDetail(DetailOpenParams),
    /// `launcher.list`
    #[serde(rename = "launcher.list")]
    LauncherList(NoParams),
    /// `launcher.scan`
    #[serde(rename = "launcher.scan")]
    LauncherScan(NoParams),
    /// `launcher.launch`
    #[serde(rename = "launcher.launch")]
    LauncherLaunch(LauncherLaunchParams),
    /// `launcher.unhide`
    #[serde(rename = "launcher.unhide")]
    LauncherUnhide(LauncherIdParams),
    /// `launcher.add`
    #[serde(rename = "launcher.add")]
    LauncherAdd(LauncherAddParams),
    /// `launcher.update`
    #[serde(rename = "launcher.update")]
    LauncherUpdate(LauncherUpdateParams),
    /// `launcher.delete`
    #[serde(rename = "launcher.delete")]
    LauncherDelete(LauncherIdParams),
    /// `log.list`
    #[serde(rename = "log.list")]
    LogList(LogListParams),
    /// `log.filters`
    #[serde(rename = "log.filters")]
    LogFilters(NoParams),
    /// `log.export`
    #[serde(rename = "log.export")]
    LogExport(LogExportParams),
    /// `log.reveal`
    #[serde(rename = "log.reveal")]
    LogReveal(LogOpenDirParams),
    /// `log.cleanup`
    #[serde(rename = "log.cleanup")]
    LogCleanup(LogCleanupParams),
    /// `cache.list`
    #[serde(rename = "cache.list")]
    CacheList(CacheListParams),
    /// `cache.clean`
    #[serde(rename = "cache.clean")]
    CacheClean(CacheCleanParams),
    /// `settings.get`
    #[serde(rename = "settings.get")]
    SettingsGet(NoParams),
    /// `settings.update`
    #[serde(rename = "settings.update")]
    SettingsUpdate(SettingsUpdateParams),
    /// `interface.select`
    #[serde(rename = "interface.select")]
    InterfaceSelect(UiSelectParams),
    /// `view.open_control_settings`
    #[serde(rename = "view.open_control_settings")]
    ViewOpenControlSettings(ControlSettingsOpenParams),
    /// `view.open_workshop`
    #[serde(rename = "view.open_workshop")]
    ViewOpenWorkshop(NoParams),
    /// `window.open_devtools`
    #[serde(rename = "window.open_devtools")]
    WindowOpenDevtools(WindowDevtoolsOpenParams),
    /// `window.minimize`
    #[serde(rename = "window.minimize")]
    WindowMinimize(NoParams),
    /// `window.toggle_maximize`
    #[serde(rename = "window.toggle_maximize")]
    WindowToggleMaximize(NoParams),
    /// `window.close`
    #[serde(rename = "window.close")]
    WindowClose(NoParams),
    /// `window.start_dragging`
    #[serde(rename = "window.start_dragging")]
    WindowStartDragging(NoParams),
    /// `window.start_resize_dragging`
    #[serde(rename = "window.start_resize_dragging")]
    WindowStartResizeDragging(WindowStartResizeDraggingParams),
    /// `window.set_always_on_top`
    #[serde(rename = "window.set_always_on_top")]
    WindowSetAlwaysOnTop(WindowAlwaysOnTopParams),
    /// `window.get_state`
    #[serde(rename = "window.get_state")]
    WindowGetState(NoParams),
    /// `theme.list`
    #[serde(rename = "theme.list")]
    ThemeList(ThemeListParams),
    /// `theme.get`
    #[serde(rename = "theme.get")]
    ThemeGet(ThemeDetailParams),
    /// `theme.select`
    #[serde(rename = "theme.select")]
    ThemeSelect(ThemeSelectParams),
    /// `theme.save_schedule`
    #[serde(rename = "theme.save_schedule")]
    ThemeSaveSchedule(ThemeScheduleSaveParams),
    /// `theme.clone`
    #[serde(rename = "theme.clone")]
    ThemeClone(ThemeCloneParams),
    /// `theme.delete`
    #[serde(rename = "theme.delete")]
    ThemeDelete(ThemeDeleteParams),
    /// `view.theme_context`
    #[serde(rename = "view.theme_context")]
    ViewThemeContext(ThemeContextUpdateParams),
    /// `interface.list`
    #[serde(rename = "interface.list")]
    InterfaceList(UiListParams),
    /// `interface.get`
    #[serde(rename = "interface.get")]
    InterfaceGet(UiDetailParams),
    /// `source.list`
    #[serde(rename = "source.list")]
    SourceList(SourceListParams),
    /// `source.register`
    #[serde(rename = "source.register")]
    SourceRegister(SourceRegisterParams),
    /// `source.scan`
    #[serde(rename = "source.scan")]
    SourceScan(SourceIdParams),
    /// `source.rename`
    #[serde(rename = "source.rename")]
    SourceRename(SourceRenameParams),
    /// `source.reveal`
    #[serde(rename = "source.reveal")]
    SourceReveal(SourceIdParams),
    /// `source.remove`
    #[serde(rename = "source.remove")]
    SourceRemove(SourceIdParams),
    /// `helper.docs`
    #[serde(rename = "helper.docs")]
    HelperDocs(NoParams),
    /// `helper.copy_prompt`
    #[serde(rename = "helper.copy_prompt")]
    HelperCopyPrompt(NoParams),
    /// `dialog.pick_directory`
    #[serde(rename = "dialog.pick_directory")]
    DialogPickDirectory(DialogPickDirectoryParams),
    /// `dialog.pick_files`
    #[serde(rename = "dialog.pick_files")]
    DialogPickFiles(DialogPickFilesParams),
    /// `dialog.alert`
    #[serde(rename = "dialog.alert")]
    DialogAlert(DialogNativeAlertParams),
    /// `dialog.resolve`
    #[serde(rename = "dialog.resolve")]
    DialogResolve(DialogResolveParams),
    /// `plugin.list`
    #[serde(rename = "plugin.list")]
    PluginList(PluginListParams),
    /// `plugin.get`
    #[serde(rename = "plugin.get")]
    PluginGet(PluginScopedParams),
    /// `plugin.update`
    #[serde(rename = "plugin.update")]
    PluginUpdate(PluginUpdateParams),
    /// `plugin.get_config`
    #[serde(rename = "plugin.get_config")]
    PluginGetConfig(PluginScopedParams),
    /// `plugin.save_config`
    #[serde(rename = "plugin.save_config")]
    PluginSaveConfig(PluginConfigSaveParams),
    /// `plugin.run`
    #[serde(rename = "plugin.run")]
    PluginRun(PluginRunParams),
    /// `plugin.close`
    #[serde(rename = "plugin.close")]
    PluginClose(PluginScopedParams),
    /// `plugin.restart`
    #[serde(rename = "plugin.restart")]
    PluginRestart(PluginRestartParams),
    /// `plugin.delete`
    #[serde(rename = "plugin.delete")]
    PluginDelete(PluginScopedParams),
    /// `plugin.clone`
    #[serde(rename = "plugin.clone")]
    PluginClone(PluginCloneParams),
    /// `plugin.reveal`
    #[serde(rename = "plugin.reveal")]
    PluginReveal(PluginScopedParams),
    /// `instance.list`
    #[serde(rename = "instance.list")]
    InstanceList(PluginInstanceListParams),
    /// `instance.get_window`
    #[serde(rename = "instance.get_window")]
    InstanceGetWindow(PluginScopedParams),
    /// `instance.set_window`
    #[serde(rename = "instance.set_window")]
    InstanceSetWindow(PluginWindowUpdateParams),
    /// `instance.center`
    #[serde(rename = "instance.center")]
    InstanceCenter(PluginScopedParams),
    /// `instance.devtools`
    #[serde(rename = "instance.devtools")]
    InstanceDevtools(PluginWindowDevtoolsParams),
    /// `import.prepare`
    #[serde(rename = "import.prepare")]
    ImportPrepare(ImportPrepareParams),
    /// `import.commit`
    #[serde(rename = "import.commit")]
    ImportCommit(ImportCommitParams),
    /// `import.from_paths`
    #[serde(rename = "import.from_paths")]
    ImportFromPaths(ImportFromPathsParams),
    /// `import.from_clipboard`
    #[serde(rename = "import.from_clipboard")]
    ImportFromClipboard(NoParams),
    /// `backup.list`
    #[serde(rename = "backup.list")]
    BackupList(BackupListParams),
    /// `backup.restore`
    #[serde(rename = "backup.restore")]
    BackupRestore(BackupRestoreParams),
    /// `backup.delete`
    #[serde(rename = "backup.delete")]
    BackupDelete(BackupDeleteParams),
    /// `backup.cleanup`
    #[serde(rename = "backup.cleanup")]
    BackupCleanup(BackupCleanupParams),
    /// `preset.list`
    #[serde(rename = "preset.list")]
    PresetList(PresetListParams),
    /// `preset.get`
    #[serde(rename = "preset.get")]
    PresetGet(PresetTargetParams),
    /// `preset.save`
    #[serde(rename = "preset.save")]
    PresetSave(PresetSaveParams),
    /// `preset.delete`
    #[serde(rename = "preset.delete")]
    PresetDelete(PresetTargetParams),
    /// `preset.run`
    #[serde(rename = "preset.run")]
    PresetRun(PresetRunParams),
    /// `preset.close`
    #[serde(rename = "preset.close")]
    PresetClose(PresetTargetParams),
    /// `preset.reopen`
    #[serde(rename = "preset.reopen")]
    PresetReopen(PresetSlotParams),
    /// `dock.get`
    #[serde(rename = "dock.get")]
    DockGet(WorkspaceIdParams),
    /// `dock.save`
    #[serde(rename = "dock.save")]
    DockSave(DockSaveParams),
    /// `wallpaper.list`
    #[serde(rename = "wallpaper.list")]
    WallpaperList(WallpaperListParams),
    /// `wallpaper.update`
    #[serde(rename = "wallpaper.update")]
    WallpaperUpdate(WallpaperUpdateParams),
    /// `wallpaper.start`
    #[serde(rename = "wallpaper.start")]
    WallpaperStart(WallpaperDisplayParams),
    /// `wallpaper.stop`
    #[serde(rename = "wallpaper.stop")]
    WallpaperStop(WallpaperDisplayParams),
    /// `permission.list`
    #[serde(rename = "permission.list")]
    PermissionList(PermissionListParams),
    /// `permission.get`
    #[serde(rename = "permission.get")]
    PermissionGet(PluginScopedParams),
    /// `permission.entries`
    #[serde(rename = "permission.entries")]
    PermissionEntries(PermissionPathParams),
    /// `view.open_permission`
    #[serde(rename = "view.open_permission")]
    ViewOpenPermission(PluginScopedParams),
    /// `permission.save`
    #[serde(rename = "permission.save")]
    PermissionSave(PermissionSaveParams),
    /// `trash.list`
    #[serde(rename = "trash.list")]
    TrashList(TrashListParams),
    /// `trash.delete`
    #[serde(rename = "trash.delete")]
    TrashDelete(TrashSoftDeleteParams),
    /// `trash.restore`
    #[serde(rename = "trash.restore")]
    TrashRestore(TrashEntryParams),
    /// `trash.purge`
    #[serde(rename = "trash.purge")]
    TrashPurge(TrashEntryParams),
    /// `trash.empty`
    #[serde(rename = "trash.empty")]
    TrashEmpty(WorkspaceIdParams),
}

impl HostRequest {
    /// 当前请求的事件名。
    pub fn event_name(&self) -> &'static str {
        match self {
            Self::WorkspaceList(_) => "workspace.list",
            Self::WorkspaceGet(_) => "workspace.get",
            Self::WorkspaceCheckPath(_) => "workspace.check_path",
            Self::WorkspaceCreate(_) => "workspace.create",
            Self::WorkspaceUpdate(_) => "workspace.update",
            Self::WorkspaceDelete(_) => "workspace.delete",
            Self::WorkspaceOpen(_) => "workspace.open",
            Self::WorkspaceClose(_) => "workspace.close",
            Self::WorkspaceMove(_) => "workspace.move",
            Self::WorkspaceRelocate(_) => "workspace.relocate",
            Self::WorkspaceReorder(_) => "workspace.reorder",
            Self::WorkspaceOpenDir(_) => "workspace.open_dir",
            Self::FileList(_) => "file.list",
            Self::FileRead(_) => "file.read",
            Self::FileSearch(_) => "file.search",
            Self::FileOpen(_) => "file.open",
            Self::FileOpenWith(_) => "file.open_with",
            Self::ViewOpenPreview(_) => "view.open_preview",
            Self::FileReveal(_) => "file.reveal",
            Self::TabList(_) => "tab.list",
            Self::TabActivate(_) => "tab.activate",
            Self::TabClose(_) => "tab.close",
            Self::TabCloseAll(_) => "tab.close_all",
            Self::TabReorder(_) => "tab.reorder",
            Self::DataReport(_) => "data.report",
            Self::DataResiduals(_) => "data.residuals",
            Self::DataCleanup(_) => "data.cleanup",
            Self::DataClearSiteData(_) => "data.clear_site_data",
            Self::SystemGetAutostart(_) => "system.get_autostart",
            Self::SystemSetAutostart(_) => "system.set_autostart",
            Self::SystemGetProxy(_) => "system.get_proxy",
            Self::ViewOpenDetail(_) => "view.open_detail",
            Self::LauncherList(_) => "launcher.list",
            Self::LauncherScan(_) => "launcher.scan",
            Self::LauncherLaunch(_) => "launcher.launch",
            Self::LauncherUnhide(_) => "launcher.unhide",
            Self::LauncherAdd(_) => "launcher.add",
            Self::LauncherUpdate(_) => "launcher.update",
            Self::LauncherDelete(_) => "launcher.delete",
            Self::LogList(_) => "log.list",
            Self::LogFilters(_) => "log.filters",
            Self::LogExport(_) => "log.export",
            Self::LogReveal(_) => "log.reveal",
            Self::LogCleanup(_) => "log.cleanup",
            Self::CacheList(_) => "cache.list",
            Self::CacheClean(_) => "cache.clean",
            Self::SettingsGet(_) => "settings.get",
            Self::SettingsUpdate(_) => "settings.update",
            Self::InterfaceSelect(_) => "interface.select",
            Self::ViewOpenControlSettings(_) => "view.open_control_settings",
            Self::ViewOpenWorkshop(_) => "view.open_workshop",
            Self::WindowOpenDevtools(_) => "window.open_devtools",
            Self::WindowMinimize(_) => "window.minimize",
            Self::WindowToggleMaximize(_) => "window.toggle_maximize",
            Self::WindowClose(_) => "window.close",
            Self::WindowStartDragging(_) => "window.start_dragging",
            Self::WindowStartResizeDragging(_) => "window.start_resize_dragging",
            Self::WindowSetAlwaysOnTop(_) => "window.set_always_on_top",
            Self::WindowGetState(_) => "window.get_state",
            Self::ThemeList(_) => "theme.list",
            Self::ThemeGet(_) => "theme.get",
            Self::ThemeSelect(_) => "theme.select",
            Self::ThemeSaveSchedule(_) => "theme.save_schedule",
            Self::ThemeClone(_) => "theme.clone",
            Self::ThemeDelete(_) => "theme.delete",
            Self::ViewThemeContext(_) => "view.theme_context",
            Self::InterfaceList(_) => "interface.list",
            Self::InterfaceGet(_) => "interface.get",
            Self::SourceList(_) => "source.list",
            Self::SourceRegister(_) => "source.register",
            Self::SourceScan(_) => "source.scan",
            Self::SourceRename(_) => "source.rename",
            Self::SourceReveal(_) => "source.reveal",
            Self::SourceRemove(_) => "source.remove",
            Self::HelperDocs(_) => "helper.docs",
            Self::HelperCopyPrompt(_) => "helper.copy_prompt",
            Self::DialogPickDirectory(_) => "dialog.pick_directory",
            Self::DialogPickFiles(_) => "dialog.pick_files",
            Self::DialogAlert(_) => "dialog.alert",
            Self::DialogResolve(_) => "dialog.resolve",
            Self::PluginList(_) => "plugin.list",
            Self::PluginGet(_) => "plugin.get",
            Self::PluginUpdate(_) => "plugin.update",
            Self::PluginGetConfig(_) => "plugin.get_config",
            Self::PluginSaveConfig(_) => "plugin.save_config",
            Self::PluginRun(_) => "plugin.run",
            Self::PluginClose(_) => "plugin.close",
            Self::PluginRestart(_) => "plugin.restart",
            Self::PluginDelete(_) => "plugin.delete",
            Self::PluginClone(_) => "plugin.clone",
            Self::PluginReveal(_) => "plugin.reveal",
            Self::InstanceList(_) => "instance.list",
            Self::InstanceGetWindow(_) => "instance.get_window",
            Self::InstanceSetWindow(_) => "instance.set_window",
            Self::InstanceCenter(_) => "instance.center",
            Self::InstanceDevtools(_) => "instance.devtools",
            Self::ImportPrepare(_) => "import.prepare",
            Self::ImportCommit(_) => "import.commit",
            Self::ImportFromPaths(_) => "import.from_paths",
            Self::ImportFromClipboard(_) => "import.from_clipboard",
            Self::BackupList(_) => "backup.list",
            Self::BackupRestore(_) => "backup.restore",
            Self::BackupDelete(_) => "backup.delete",
            Self::BackupCleanup(_) => "backup.cleanup",
            Self::PresetList(_) => "preset.list",
            Self::PresetGet(_) => "preset.get",
            Self::PresetSave(_) => "preset.save",
            Self::PresetDelete(_) => "preset.delete",
            Self::PresetRun(_) => "preset.run",
            Self::PresetClose(_) => "preset.close",
            Self::PresetReopen(_) => "preset.reopen",
            Self::DockGet(_) => "dock.get",
            Self::DockSave(_) => "dock.save",
            Self::WallpaperList(_) => "wallpaper.list",
            Self::WallpaperUpdate(_) => "wallpaper.update",
            Self::WallpaperStart(_) => "wallpaper.start",
            Self::WallpaperStop(_) => "wallpaper.stop",
            Self::PermissionList(_) => "permission.list",
            Self::PermissionGet(_) => "permission.get",
            Self::PermissionEntries(_) => "permission.entries",
            Self::ViewOpenPermission(_) => "view.open_permission",
            Self::PermissionSave(_) => "permission.save",
            Self::TrashList(_) => "trash.list",
            Self::TrashDelete(_) => "trash.delete",
            Self::TrashRestore(_) => "trash.restore",
            Self::TrashPurge(_) => "trash.purge",
            Self::TrashEmpty(_) => "trash.empty",
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HOST_EVENTS;
    use super::HostEventSurface;
    use super::HostRequest;
    use super::host_event;
    use super::is_host_event;

    // 覆盖：事件名唯一、摘要与类型名非空、调用面分类正确、典型请求可解码。
    #[test]
    fn event_table_and_requests_are_consistent() -> anyhow::Result<()> {
        let mut names: Vec<&str> = HOST_EVENTS.iter().map(|item| item.name).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "duplicate host event names");
        for spec in HOST_EVENTS {
            assert!(!spec.summary.is_empty(), "{} missing summary", spec.name);
            assert!(
                !spec.data_type.is_empty(),
                "{} missing data_type",
                spec.name
            );
            assert!(
                !spec.result_type.is_empty(),
                "{} missing result_type",
                spec.name
            );
        }
        assert_eq!(
            host_event("window.minimize").map(|item| item.surface),
            Some(HostEventSurface::Ui)
        );
        assert_eq!(
            host_event("workspace.create").map(|item| item.surface),
            Some(HostEventSurface::Business)
        );
        assert!(!is_host_event("workspace.detail"));
        assert!(!is_host_event("not.exist"));

        let create: HostRequest = serde_json::from_value(serde_json::json!({
            "event": "workspace.create",
            "data": { "path": "/tmp/demo" }
        }))?;
        assert_eq!(create.event_name(), "workspace.create");

        let minimize: HostRequest = serde_json::from_value(serde_json::json!({
            "event": "window.minimize",
            "data": {}
        }))?;
        assert_eq!(minimize.event_name(), "window.minimize");

        // 入参缺必填字段：解码失败（由分发层映射为 INVALID_ARGUMENT）。
        let bad = serde_json::from_value::<HostRequest>(serde_json::json!({
            "event": "workspace.create",
            "data": {}
        }));
        assert!(bad.is_err());
        // 未知事件：解码失败（由分发层映射为 NOT_SUPPORTED）。
        let unknown = serde_json::from_value::<HostRequest>(serde_json::json!({
            "event": "workspace.detail",
            "data": {}
        }));
        assert!(unknown.is_err());
        Ok(())
    }
    // 覆盖：导出事件清单与类型映射到共享类型目录；TS 侧 HostEventMap 与方法名清单由这里生成。
    #[test]
    fn export_bindings_host_events() -> anyhow::Result<()> {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("frontend")
            .join("shared")
            .join("types");
        std::fs::create_dir_all(&directory)?;
        let mut types: Vec<&str> = Vec::new();
        for spec in HOST_EVENTS {
            if spec.data_type != "NoParams" && !types.contains(&spec.data_type) {
                types.push(spec.data_type);
            }
            if !types.contains(&spec.result_type) {
                types.push(spec.result_type);
            }
        }
        types.sort_unstable();
        let mut output = String::new();
        output.push_str("// 由 Rust 事件表自动生成，禁止手改。\n\n");
        for item in &types {
            output.push_str(&format!(
                "import type {{ {item} }} from \"@cogx/shared/types/{item}\";\n"
            ));
        }
        output.push_str("\n/// 单个宿主事件的契约：入参（无参为 void）与返回类型。\n");
        output.push_str("export interface HostEventContract<Data, Result> {\n");
        output.push_str("  data: Data;\n  result: Result;\n}\n\n");
        output.push_str(
            "/// 宿主事件到入参/返回类型的完整映射，事件名与 Rust `HOST_EVENTS` 一致。\n",
        );
        output.push_str("export interface HostEventMap {\n");
        for spec in HOST_EVENTS {
            let data_type = if spec.data_type == "NoParams" {
                "void"
            } else {
                spec.data_type
            };
            output.push_str(&format!(
                "  \"{}\": HostEventContract<{}, {}>;\n",
                spec.name, data_type, spec.result_type
            ));
        }
        output.push_str("}\n\n");
        output.push_str("export const HOST_EVENT_NAMES = [\n");
        for spec in HOST_EVENTS {
            output.push_str(&format!("  \"{}\",\n", spec.name));
        }
        output.push_str("] as const;\n\n");
        output.push_str("export const UI_EVENT_NAMES = [\n");
        for spec in HOST_EVENTS {
            if spec.surface == HostEventSurface::Ui {
                output.push_str(&format!("  \"{}\",\n", spec.name));
            }
        }
        output.push_str("] as const;\n\n");
        output.push_str("export const BUSINESS_EVENT_NAMES = [\n");
        for spec in HOST_EVENTS {
            if spec.surface == HostEventSurface::Business {
                output.push_str(&format!("  \"{}\",\n", spec.name));
            }
        }
        output.push_str("] as const;\n");
        std::fs::write(directory.join("host_events.ts"), output)?;
        Ok(())
    }
}
