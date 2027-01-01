//! 宿主事件契约：事件名、调用面（business / ui）、摘要、入参与出参类型，以及带标签的请求枚举。
//!
//! 全部事件只在 `host_events!` 清单里声明一次，由宏同时生成 `HOST_EVENTS` 表、`HostRequest`
//! 枚举与 `event_name()`；事件名、入参类型与枚举变体天然一一对应，不存在两处手写漂移。
//! 分发层对 `HostRequest` 做穷尽 match，漏事件或参数类型不匹配都在编译期暴露；
//! typegen 依据 `HOST_EVENTS` 生成前端的 `HostEventMap`。

use serde::Deserialize;
use ts_rs::TS;

use crate::contract::shortcut::ShortcutUpdateParams;

use super::params::{
    BackupCleanupParams, BackupDeleteParams, BackupListParams, BackupRestoreParams,
    CacheCleanParams, CacheListParams, ControlSettingsOpenParams, DataReportParams,
    DataResidualsParams, DetailOpenParams, DialogAlertParams, DialogPickDirectoryParams,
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
    WorkspaceCreateParams, WorkspaceFileCreateParams, WorkspaceFileListParams,
    WorkspaceFileOpenParams, WorkspaceFileOpenWithParams, WorkspaceFileReadParams,
    WorkspaceFileSearchParams, WorkspaceIdParams, WorkspaceListParams, WorkspacePathCheckParams,
    WorkspacePathParams, WorkspaceReorderParams, WorkspaceTabTargetParams,
    WorkspaceTabsCloseAllParams, WorkspaceTabsReorderParams, WorkspaceUpdateParams,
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

/// 声明全部宿主事件：一条记录同时生成事件表、请求枚举与事件名回读。
///
/// 每条写法：`"<域>.<动作>" => 变体名(入参类型) -> 出参类型, 调用面, "摘要";`
macro_rules! host_events {
    ($(
        $name:literal => $variant:ident ( $data:ty ) -> $result:ty, $surface:ident, $summary:literal
    );* $(;)?) => {
        /// 宿主事件总表：事件注册、分发校验、typegen 与文档摘要的唯一来源。
        pub const HOST_EVENTS: &[HostEventSpec] = &[
            $(
                HostEventSpec {
                    name: $name,
                    surface: HostEventSurface::$surface,
                    summary: $summary,
                    data_type: stringify!($data),
                    result_type: stringify!($result),
                },
            )*
        ];

        /// 宿主事件请求：wire 形如 `{ "event": "workspace.create", "data": { ... } }`。
        #[derive(Debug, Clone, Deserialize)]
        #[serde(tag = "event", content = "data")]
        pub enum HostRequest {
            $(
                #[doc = concat!("`", $name, "`")]
                #[serde(rename = $name)]
                $variant($data),
            )*
        }

        impl HostRequest {
            /// 当前请求的事件名。
            pub fn event_name(&self) -> &'static str {
                match self {
                    $(
                        Self::$variant(_) => $name,
                    )*
                }
            }
        }

        // 测试辅助：由同一份清单导出的枚举事件名列表，用于与 HOST_EVENTS 表比对。
        #[cfg(test)]
        const EVENT_NAMES_FROM_ENUM: &[&str] = &[$( $name ),*];
    };
}

host_events! {
    "workspace.list" => WorkspaceList(WorkspaceListParams) -> WorkspaceListResult, Business, "列出全部已登记工作区";
    "workspace.get" => WorkspaceGet(WorkspaceIdParams) -> WorkspaceView, Business, "读取单个工作区";
    "workspace.check_path" => WorkspaceCheckPath(WorkspacePathCheckParams) -> WorkspacePathCheckResult, Business, "检查目录是否可用于登记工作区";
    "workspace.create" => WorkspaceCreate(WorkspaceCreateParams) -> WorkspaceView, Business, "登记或创建新工作区";
    "workspace.update" => WorkspaceUpdate(WorkspaceUpdateParams) -> WorkspaceView, Business, "更新工作区名称与偏好";
    "workspace.delete" => WorkspaceDelete(WorkspaceIdParams) -> OkResult, Business, "注销工作区登记并回收短 ID";
    "workspace.open" => WorkspaceOpen(WorkspaceIdParams) -> WorkspaceView, Business, "打开工作区运行时";
    "workspace.close" => WorkspaceClose(WorkspaceCloseParams) -> WorkspaceView, Business, "关闭工作区运行时";
    "workspace.move" => WorkspaceMove(WorkspacePathParams) -> WorkspaceView, Business, "移动工作区目录";
    "workspace.relocate" => WorkspaceRelocate(WorkspacePathParams) -> WorkspaceView, Business, "重新定位工作区目录";
    "workspace.reorder" => WorkspaceReorder(WorkspaceReorderParams) -> WorkspaceCollectionResult, Business, "调整工作区列表顺序";
    "workspace.open_dir" => WorkspaceOpenDir(WorkspaceIdParams) -> OkResult, Business, "用已选程序打开工作区目录";
    "file.list" => FileList(WorkspaceFileListParams) -> WorkspaceFileListResult, Business, "列出工作区目录内容（文件列表）";
    "file.create" => FileCreate(WorkspaceFileCreateParams) -> WorkspaceFileEntry, Business, "在工作区目录内新建空文件";
    "file.read" => FileRead(WorkspaceFileReadParams) -> WorkspaceFilePreviewResult, Business, "读取工作区文件只读预览";
    "file.search" => FileSearch(WorkspaceFileSearchParams) -> WorkspaceFileSearchResult, Business, "搜索工作区文件名与文本内容";
    "file.open" => FileOpen(WorkspaceFileOpenParams) -> WorkspaceTabsResult, Ui, "由 Rust 解析文件处理器并打开文件标签页";
    "file.open_with" => FileOpenWith(WorkspaceFileOpenWithParams) -> OkResult, Business, "用指定启动器或系统默认程序打开工作区文件";
    "view.open_preview" => ViewOpenPreview(WorkspaceFileOpenParams) -> OkResult, Ui, "在独立预览窗口打开工作区文件";
    "file.reveal" => FileReveal(WorkspaceFileOpenParams) -> OkResult, Business, "在系统文件管理器中显示并选中工作区文件";
    "tab.list" => TabList(WorkspaceIdParams) -> WorkspaceTabsResult, Ui, "读取工作区标签页列表与激活项";
    "tab.activate" => TabActivate(WorkspaceTabTargetParams) -> WorkspaceTabsResult, Ui, "激活工作区指定标签页";
    "tab.close" => TabClose(WorkspaceTabTargetParams) -> WorkspaceTabsResult, Business, "关闭工作区指定标签页（插件或预设标签会结束对应实例）";
    "tab.close_all" => TabCloseAll(WorkspaceTabsCloseAllParams) -> WorkspaceTabsResult, Business, "关闭工作区全部标签页（同步结束插件与预设实例）";
    "tab.reorder" => TabReorder(WorkspaceTabsReorderParams) -> WorkspaceTabsResult, Ui, "调整工作区标签页顺序";
    "data.report" => DataReport(DataReportParams) -> WorkspaceDataView, Business, "统计工作区数据占用";
    "data.residuals" => DataResiduals(DataResidualsParams) -> DataResidualsResult, Business, "扫描残留数据与残留备份";
    "data.cleanup" => DataCleanup(WorkspaceCleanupParams) -> DataCleanupResult, Business, "清理插件配置、数据、授权或全部残留";
    "data.clear_site_data" => DataClearSiteData(PluginScopedParams) -> DataClearSiteDataResult, Business, "清除 Weblet 站点数据";
    "system.get_autostart" => SystemGetAutostart(NoParams) -> AutostartResult, Business, "读取开机自启状态";
    "system.set_autostart" => SystemSetAutostart(SystemAutostartSetParams) -> AutostartResult, Business, "设置开机自启";
    "system.get_proxy" => SystemGetProxy(NoParams) -> SystemProxyResult, Business, "读取当前系统手动代理";
    "view.open_detail" => ViewOpenDetail(DetailOpenParams) -> OkResult, Ui, "打开插件详情、分屏预设编辑或说明书独立窗口";
    "launcher.list" => LauncherList(NoParams) -> LauncherListResult, Business, "列出内置、系统扫描与手动添加的启动器";
    "launcher.scan" => LauncherScan(NoParams) -> LauncherListResult, Business, "重新扫描系统已安装应用";
    "launcher.launch" => LauncherLaunch(LauncherLaunchParams) -> OkResult, Business, "直接启动程序启动器";
    "launcher.unhide" => LauncherUnhide(LauncherIdParams) -> RemovedResult, Business, "取消隐藏程序启动器";
    "launcher.add" => LauncherAdd(LauncherAddParams) -> LauncherView, Business, "手动添加启动器";
    "launcher.update" => LauncherUpdate(LauncherUpdateParams) -> LauncherView, Business, "更新启动器名称、图标、参数与能力";
    "launcher.delete" => LauncherDelete(LauncherIdParams) -> RemovedResult, Business, "删除手动或扫描到的启动器";
    "log.list" => LogList(LogListParams) -> LogQueryResult, Business, "分页查询日志";
    "log.filters" => LogFilters(NoParams) -> LogFilterOptionsResult, Business, "读取日志筛选选项";
    "log.export" => LogExport(LogExportParams) -> LogExportResult, Business, "导出筛选后的日志";
    "log.reveal" => LogReveal(LogOpenDirParams) -> OkResult, Business, "打开日志存储目录或导出目录";
    "log.cleanup" => LogCleanup(LogCleanupParams) -> LogCleanupResult, Business, "清理过期日志";
    "cache.list" => CacheList(CacheListParams) -> CacheListView, Business, "扫描全局缓存";
    "cache.clean" => CacheClean(CacheCleanParams) -> CacheCleanResult, Business, "清理指定缓存";
    "settings.get" => SettingsGet(NoParams) -> GlobalSettings, Business, "读取全局设置";
    "settings.update" => SettingsUpdate(SettingsUpdateParams) -> GlobalSettings, Business, "更新全局设置";
    "ui.select" => UiSelect(UiSelectParams) -> OkResult, Business, "切换当前 UI 并重载窗口";
    "view.open_control_settings" => ViewOpenControlSettings(ControlSettingsOpenParams) -> OkResult, Ui, "打开控制中心并定位到工作区设置页面";
    "view.open_workshop" => ViewOpenWorkshop(NoParams) -> OkResult, Ui, "打开控制中心并定位到 CogX 工坊首页";
    "window.open_devtools" => WindowOpenDevtools(WindowDevtoolsOpenParams) -> OkResult, Ui, "打开指定或当前窗口的开发者工具";
    "window.minimize" => WindowMinimize(NoParams) -> OkResult, Ui, "最小化当前宿主窗口";
    "window.toggle_maximize" => WindowToggleMaximize(NoParams) -> WindowStateResult, Ui, "切换当前宿主窗口最大化状态";
    "window.close" => WindowClose(NoParams) -> OkResult, Ui, "关闭当前宿主窗口";
    "window.start_dragging" => WindowStartDragging(NoParams) -> OkResult, Ui, "开始拖动当前宿主窗口";
    "window.start_resize_dragging" => WindowStartResizeDragging(WindowStartResizeDraggingParams) -> OkResult, Ui, "开始缩放当前宿主窗口";
    "window.set_always_on_top" => WindowSetAlwaysOnTop(WindowAlwaysOnTopParams) -> OkResult, Ui, "设置当前宿主窗口置顶状态";
    "window.get_state" => WindowGetState(NoParams) -> WindowStateResult, Ui, "读取当前宿主窗口状态与平台";
    "theme.list" => ThemeList(ThemeListParams) -> ThemeListResult, Business, "列出可用主题";
    "theme.get" => ThemeGet(ThemeDetailParams) -> ThemeDetailView, Business, "读取主题详情与说明书";
    "theme.select" => ThemeSelect(ThemeSelectParams) -> OkResult, Business, "切换全局或工作区主题";
    "theme.save_schedule" => ThemeSaveSchedule(ThemeScheduleSaveParams) -> ThemeScheduleConfig, Business, "保存主题时间表";
    "theme.clone" => ThemeClone(ThemeCloneParams) -> ThemeView, Business, "克隆主题";
    "theme.delete" => ThemeDelete(ThemeDeleteParams) -> OkResult, Business, "删除主题";
    "view.theme_context" => ViewThemeContext(ThemeContextUpdateParams) -> OkResult, Ui, "上报控制中心当前域与工作区上下文";
    "ui.list" => UiList(UiListParams) -> UiListResult, Business, "列出可用 UI";
    "ui.get" => UiGet(UiDetailParams) -> UiDetailView, Business, "读取 UI 详情";
    "source.list" => SourceList(SourceListParams) -> MountSourceListResult, Business, "列出挂载源";
    "source.register" => SourceRegister(SourceRegisterParams) -> MountSourceView, Business, "登记本地挂载源";
    "source.scan" => SourceScan(SourceIdParams) -> MountSourceView, Business, "重新扫描挂载源";
    "source.rename" => SourceRename(SourceRenameParams) -> MountSourceView, Business, "重命名挂载源";
    "source.reveal" => SourceReveal(SourceIdParams) -> OkResult, Business, "在系统文件管理器中打开挂载源目录";
    "source.remove" => SourceRemove(SourceIdParams) -> RemovedResult, Business, "移除挂载源";
    "helper.docs" => HelperDocs(NoParams) -> HelperDocsResult, Business, "读取 AI 助手内置文档";
    "helper.copy_prompt" => HelperCopyPrompt(NoParams) -> HelperCopyResult, Business, "合并 AI 助手文档与工作区路径并复制到剪贴板";
    "helper.download_types" => HelperDownloadTypes(NoParams) -> HelperDownloadResult, Business, "把插件类型声明下载到系统下载目录";
    "shortcut.list" => ShortcutList(NoParams) -> ShortcutListResult, Business, "读取快捷键绑定、可绑定事件目录与运行时冲突状态";
    "shortcut.update" => ShortcutUpdate(ShortcutUpdateParams) -> ShortcutListResult, Business, "保存全局与应用内快捷键绑定";
    "shortcut.reset" => ShortcutReset(NoParams) -> ShortcutListResult, Business, "恢复默认快捷键绑定";
    "dialog.pick_directory" => DialogPickDirectory(DialogPickDirectoryParams) -> DialogPickDirectoryResult, Ui, "打开目录选择器";
    "dialog.pick_files" => DialogPickFiles(DialogPickFilesParams) -> DialogPickFilesResult, Ui, "打开文件选择器";
    "dialog.alert" => DialogAlert(DialogAlertParams) -> OkResult, Ui, "弹出系统原生提示";
    "dialog.resolve" => DialogResolve(DialogResolveParams) -> ResolvedResult, Ui, "统一处理各类弹窗回执";
    "plugin.list" => PluginList(PluginListParams) -> PluginListResult, Business, "列出工作区插件资源";
    "plugin.get" => PluginGet(PluginScopedParams) -> PluginDetailView, Business, "读取插件资源与说明书";
    "plugin.update" => PluginUpdate(PluginUpdateParams) -> PluginView, Business, "合并更新插件登记项";
    "plugin.get_config" => PluginGetConfig(PluginScopedParams) -> PluginConfig, Business, "读取插件配置生效值与 schema";
    "plugin.save_config" => PluginSaveConfig(PluginConfigSaveParams) -> PluginConfig, Business, "保存插件配置";
    "plugin.run" => PluginRun(PluginRunParams) -> PluginView, Business, "按目标模式运行、聚焦或切换插件";
    "plugin.close" => PluginClose(PluginScopedParams) -> OkResult, Business, "关闭插件实例";
    "plugin.restart" => PluginRestart(PluginRestartParams) -> PluginView, Business, "按当前或指定形态彻底重启插件实例";
    "plugin.delete" => PluginDelete(PluginScopedParams) -> RemovedResult, Business, "删除私有插件源码";
    "plugin.clone" => PluginClone(PluginCloneParams) -> PluginView, Business, "克隆插件为新的私有插件";
    "plugin.reveal" => PluginReveal(PluginScopedParams) -> OkResult, Business, "在系统文件管理器中打开插件源码目录";
    "instance.list" => InstanceList(PluginInstanceListParams) -> PluginInstanceListResult, Business, "列出运行中插件实例快照";
    "instance.get_window" => InstanceGetWindow(PluginScopedParams) -> PluginWindowResult, Business, "读取插件 Solo 窗口外观设置";
    "instance.set_window" => InstanceSetWindow(PluginWindowUpdateParams) -> PluginWindowResult, Business, "更新插件 Solo 窗口外观设置";
    "instance.center" => InstanceCenter(PluginScopedParams) -> RunningPluginView, Business, "把插件窗口居中";
    "instance.devtools" => InstanceDevtools(PluginWindowDevtoolsParams) -> RunningPluginView, Business, "开关插件窗口开发者工具";
    "import.prepare" => ImportPrepare(ImportPrepareParams) -> ImportPrepareResult, Business, "展开暂存源码并扫描候选资源";
    "import.commit" => ImportCommit(ImportCommitParams) -> ImportCommitResult, Business, "把候选资源导入工作区";
    "import.from_paths" => ImportFromPaths(ImportFromPathsParams) -> ImportFromPathsResult, Business, "从本地路径创建导入暂存会话";
    "import.from_clipboard" => ImportFromClipboard(NoParams) -> ImportClipboardResult, Business, "读取系统剪贴板内容供源码导入";
    "backup.list" => BackupList(BackupListParams) -> BackupListResult, Business, "列出插件或主题备份";
    "backup.restore" => BackupRestore(BackupRestoreParams) -> BackupRestoreResult, Business, "恢复指定备份快照";
    "backup.delete" => BackupDelete(BackupDeleteParams) -> BackupDeleteResult, Business, "删除单份源码备份快照";
    "backup.cleanup" => BackupCleanup(BackupCleanupParams) -> BackupCleanupResult, Business, "按保留条数或天数清理备份";
    "preset.list" => PresetList(PresetListParams) -> PresetListResult, Business, "列出分屏预设";
    "preset.get" => PresetGet(PresetTargetParams) -> PresetView, Business, "读取单个分屏预设";
    "preset.save" => PresetSave(PresetSaveParams) -> PresetView, Business, "保存分屏预设";
    "preset.delete" => PresetDelete(PresetTargetParams) -> RemovedResult, Business, "删除分屏预设";
    "preset.run" => PresetRun(PresetRunParams) -> PresetView, Business, "按目标模式运行分屏预设";
    "preset.close" => PresetClose(PresetTargetParams) -> PresetView, Business, "关闭分屏预设";
    "preset.reopen" => PresetReopen(PresetSlotParams) -> OkResult, Business, "重新打开分屏预设槽位中的插件";
    "dock.get" => DockGet(WorkspaceIdParams) -> DockConfig, Business, "读取插件坞配置";
    "dock.save" => DockSave(DockSaveParams) -> DockConfig, Business, "保存插件坞配置";
    "wallpaper.list" => WallpaperList(WallpaperListParams) -> WallpaperListResult, Business, "列出全局显示器壁纸槽位";
    "wallpaper.update" => WallpaperUpdate(WallpaperUpdateParams) -> WallpaperListResult, Business, "保存显示器槽位选中的目标";
    "wallpaper.start" => WallpaperStart(WallpaperDisplayParams) -> WallpaperListResult, Business, "在指定显示器启动壁纸";
    "wallpaper.stop" => WallpaperStop(WallpaperDisplayParams) -> WallpaperListResult, Business, "停止指定显示器的壁纸";
    "permission.list" => PermissionList(PermissionListParams) -> PermissionListResult, Business, "列出工作区全部授权记录";
    "permission.get" => PermissionGet(PluginScopedParams) -> AuthRecord, Business, "读取单个插件授权记录";
    "permission.entries" => PermissionEntries(PermissionPathParams) -> PermissionEntriesResult, Business, "列出授权文件树的目录与文件";
    "view.open_permission" => ViewOpenPermission(PluginScopedParams) -> OkResult, Ui, "打开独立授权弹窗";
    "permission.save" => PermissionSave(PermissionSaveParams) -> AuthRecord, Business, "保存完整授权记录";
    "trash.list" => TrashList(TrashListParams) -> TrashListView, Business, "列出回收站条目";
    "trash.delete" => TrashDelete(TrashSoftDeleteParams) -> TrashEntryView, Business, "把工作区文件移入回收站";
    "trash.restore" => TrashRestore(TrashEntryParams) -> TrashEntryView, Business, "从回收站恢复条目";
    "trash.purge" => TrashPurge(TrashEntryParams) -> RemovedResult, Business, "彻底删除回收站条目";
    "trash.empty" => TrashEmpty(WorkspaceIdParams) -> TrashEmptyResult, Business, "清空回收站";
}

/// 需要写系统审计日志的宿主事件（状态变更类）；查询类事件不记。
///
/// 与《4.3.安全与权限模型》的「审计与限流」保持一致；新增状态变更事件时同步补充。
pub const HOST_AUDIT_EVENTS: &[&str] = &[
    "workspace.create",
    "workspace.update",
    "workspace.delete",
    "workspace.move",
    "workspace.relocate",
    "workspace.reorder",
    "file.create",
    "data.cleanup",
    "data.clear_site_data",
    "system.set_autostart",
    "launcher.unhide",
    "launcher.add",
    "launcher.update",
    "launcher.delete",
    "log.cleanup",
    "cache.clean",
    "settings.update",
    "ui.select",
    "theme.select",
    "theme.save_schedule",
    "theme.clone",
    "theme.delete",
    "source.register",
    "source.scan",
    "source.rename",
    "source.remove",
    "shortcut.update",
    "shortcut.reset",
    "plugin.update",
    "plugin.save_config",
    "plugin.run",
    "plugin.close",
    "plugin.restart",
    "plugin.delete",
    "plugin.clone",
    "instance.set_window",
    "import.commit",
    "import.from_paths",
    "backup.restore",
    "backup.delete",
    "backup.cleanup",
    "preset.save",
    "preset.delete",
    "preset.run",
    "preset.close",
    "preset.reopen",
    "dock.save",
    "wallpaper.update",
    "wallpaper.start",
    "wallpaper.stop",
    "permission.save",
    "trash.delete",
    "trash.restore",
    "trash.purge",
    "trash.empty",
];

/// 判断宿主事件是否属于需要写审计日志的状态变更范围。
pub fn host_event_audited(name: &str) -> bool {
    HOST_AUDIT_EVENTS.contains(&name)
}

/// 按事件名查声明。
pub fn host_event(name: &str) -> Option<&'static HostEventSpec> {
    HOST_EVENTS.iter().find(|item| item.name == name)
}

/// 判断事件名是否属于宿主事件表。
pub fn is_host_event(name: &str) -> bool {
    host_event(name).is_some()
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::EVENT_NAMES_FROM_ENUM;
    use super::HOST_AUDIT_EVENTS;
    use super::HOST_EVENTS;
    use super::HostEventSurface;
    use super::HostRequest;
    use super::host_event;
    use super::host_event_audited;
    use super::is_host_event;

    // 覆盖：审计事件清单中的每个名字都必须是真实存在的宿主事件，且不允许重复。
    #[test]
    fn audit_event_list_matches_registry() {
        let mut names: Vec<&str> = HOST_AUDIT_EVENTS.to_vec();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "duplicate audit event names");
        for name in HOST_AUDIT_EVENTS {
            assert!(
                host_event(name).is_some(),
                "{name} missing from HOST_EVENTS"
            );
            assert!(host_event_audited(name));
        }
        assert!(!host_event_audited("workspace.list"));
        assert!(!host_event_audited("window.minimize"));
    }

    // 覆盖：事件表与枚举变体集合一致、事件名唯一、摘要与类型名非空、调用面分类正确、典型请求可解码。
    #[test]
    fn event_table_and_requests_are_consistent() -> anyhow::Result<()> {
        let mut names: Vec<&str> = HOST_EVENTS.iter().map(|item| item.name).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "duplicate host event names");
        let mut enum_names: Vec<&str> = EVENT_NAMES_FROM_ENUM.to_vec();
        enum_names.sort_unstable();
        assert_eq!(names, enum_names, "event table and enum variants diverged");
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

    // 覆盖：调用面归属按“是否改变运行/持久状态或结束实例”划死，防止无意改动。
    #[test]
    fn event_surfaces_classification_is_pinned() {
        let cases = [
            // 会结束插件或预设实例、改变持久状态：归 business，CLI / DeepLink / AI 可直接调用。
            ("tab.close", HostEventSurface::Business),
            ("tab.close_all", HostEventSurface::Business),
            ("workspace.create", HostEventSurface::Business),
            ("workspace.update", HostEventSurface::Business),
            ("plugin.run", HostEventSurface::Business),
            ("preset.run", HostEventSurface::Business),
            ("ui.select", HostEventSurface::Business),
            // 宿主窗口专属动作：标签栏视图、弹窗、导航与窗口按钮归 ui。
            ("tab.list", HostEventSurface::Ui),
            ("tab.activate", HostEventSurface::Ui),
            ("tab.reorder", HostEventSurface::Ui),
            ("file.open", HostEventSurface::Ui),
            ("dialog.alert", HostEventSurface::Ui),
            ("window.minimize", HostEventSurface::Ui),
            ("view.open_preview", HostEventSurface::Ui),
        ];
        for (name, expected) in cases {
            let spec =
                host_event(name).unwrap_or_else(|| panic!("{name} missing from HOST_EVENTS"));
            assert_eq!(spec.surface, expected, "{name} surface changed");
        }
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
