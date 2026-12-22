// 宿主 API 类型定义：公开方法表、参数与 wire 结果形状，字段保持 snake_case。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { BackupCleanupResult } from "@shared/types/BackupCleanupResult";
import type { CacheReportView } from "@shared/types/CacheReportView";
import type { DockConfig } from "@shared/types/DockConfig";
import type { ExitMode } from "@shared/types/ExitMode";
import type { ExternalEditor } from "@shared/types/ExternalEditor";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { LogCleanupResult } from "@shared/types/LogCleanupResult";
import type { LogExportResult } from "@shared/types/LogExportResult";
import type { LogQueryResult } from "@shared/types/LogQueryResult";
import type { MountSourceView } from "@shared/types/MountSourceView";
import type { NotifyAckAction } from "@shared/types/NotifyAckAction";
import type { PermissionNetworkPatch } from "@shared/types/PermissionNetworkPatch";
import type { PermissionWorkspacePatch } from "@shared/types/PermissionWorkspacePatch";
import type { PluginBackupView } from "@shared/types/PluginBackupView";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginPermissions } from "@shared/types/PluginPermissions";
import type { PluginReadme } from "@shared/types/PluginReadme";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetInput } from "@shared/types/PresetInput";
import type { PresetView } from "@shared/types/PresetView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { StartupMode } from "@shared/types/StartupMode";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { UiLabels } from "@shared/types/UiLabels";
import type { UiLanguage } from "@shared/types/UiLanguage";
import type { WorkspaceCleanupTarget } from "@shared/types/WorkspaceCleanupTarget";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";

/// 暂存区准备结果：候选来源名与可导入项。
export interface PrepareStagingResult {
  staging_id: string;
  source_name: string;
  candidates: ImportCandidateView[];
}

/// 回收站列表返回：条目、占用与提醒阈值。
export interface TrashListResult {
  entries: TrashEntryView[];
  size_bytes: number;
  warn_bytes: number;
}

/// 权限读取返回：用户授权记录与插件声明权限。
export interface PermissionInfo {
  record: AuthRecord;
  declared: PluginPermissions | null;
}

/// 日志筛选条件：类型、级别、工作区与插件。
export interface LogFilterParams {
  log_type?: string;
  levels?: string[];
  workspace_id?: string;
  plugin_id?: string;
}

/// 日志查询参数：筛选条件加偏移与条数。
export interface LogQueryParams extends LogFilterParams {
  offset?: number;
  limit?: number;
}

/// 日志清理参数：日志类型与日期范围。
export interface LogCleanupParams {
  log_type?: string;
  before_date?: string;
  from_date?: string;
  to_date?: string;
}

/// 缓存清理结果：清理的会话数与释放字节数。
export interface CacheCleanResult {
  removed_sessions: number;
  freed_bytes: number;
}

/// 全局设置补丁：只包含需要更新的字段。
export interface SettingsPatch {
  startup_mode?: StartupMode;
  batch_startup_enabled?: boolean;
  exit_mode?: ExitMode;
}

/// 插件配置读取结果：生效值与 schema 定义。
export interface PluginConfigInfo {
  config: PluginConfig;
  schema: JsonValue;
}

/// 备份清理参数：保留条数与过期天数至少给一项。
export interface BackupCleanupOptions {
  keep_count?: number;
  older_than_days?: number;
}

/// 备份列表返回解包形状。
export interface BackupListResult {
  backups: PluginBackupView[];
}

/// 备份回退返回解包形状。
export interface BackupRestoreResult {
  restored: boolean;
}

/// 工作区更新补丁：只包含需要更新的字段，至少给一项。
export interface WorkspaceUpdatePatch {
  name?: string;
  open_on_startup?: boolean;
  clear_auth_on_update?: boolean;
  external_editor?: ExternalEditor;
}

/// 工作区清理结果：释放字节数与涉及的插件数。
export interface WorkspaceCleanupResult {
  freed_bytes: number;
  plugin_count: number;
}

/// 插件更新补丁：只包含需要更新的字段；default_mode 传 null 清空覆盖。
export interface PluginUpdatePatch {
  favorited?: boolean;
  enabled?: boolean;
  auto_reload?: boolean;
  navbar?: boolean;
  open_with_workspace?: boolean;
  default_mode?: PluginMode | null;
}

/// Solo/Weblet 窗口外观局部更新：只包含需要修改的字段，background_color 传 null 清空。
export interface WindowAppearancePatch {
  always_on_top?: boolean;
  click_through?: boolean;
  frame?: boolean;
  opacity?: number;
  background_color?: string | null;
}

/// 授权更新补丁：只包含需要更新的项，可一次更新多项。
export interface PermissionUpdatePatch {
  network?: PermissionNetworkPatch;
  workspace?: PermissionWorkspacePatch;
  quota_mb?: number;
}

/// 宿主推送事件名：与 Rust 侧 `HOST_EVENTS` 的已知事件保持一致。
export type HostPushEvent =
  | "workspaces-changed"
  | "plugins-changed"
  | "presets-changed"
  | "dock-changed"
  | "preset-focus"
  | "settings-open"
  | "permissions-changed"
  | "import-progress"
  | "language-changed"
  | "plugin-rate-limit";

/// 宿主推送处理函数：事件名收窄为已知事件，负载仍按各事件约定读取 JSON 字段。
export type HostPushHandler = (event: HostPushEvent, data: JsonValue) => void;

/// 宿主 API 方法表：方法名与 `host-api.md` 的 wire 方法一一对应，禁止视图层裸写 WS 调用。
export interface HostApi {
  workspaceList(): Promise<WorkspaceView[]>;
  workspaceRegister(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  workspaceUpdate(workspaceId: string, patch: WorkspaceUpdatePatch): Promise<WorkspaceView>;
  workspaceOpen(workspaceId: string): Promise<WorkspaceView>;
  workspaceClose(workspaceId: string): Promise<WorkspaceView>;
  workspaceUnregister(workspaceId: string): Promise<WorkspaceView>;
  workspaceMove(workspaceId: string, path: string): Promise<WorkspaceView>;
  workspaceRelocate(workspaceId: string, path: string): Promise<WorkspaceView>;
  workspaceReorder(workspaceIds: string[]): Promise<WorkspaceView[]>;
  workspaceOpenDir(workspaceId: string): Promise<void>;
  workspaceOpenEditor(workspaceId: string): Promise<void>;
  workspaceDataReport(workspaceId: string): Promise<WorkspaceDataView>;
  workspaceResidualList(workspaceId: string): Promise<ResidualReportView>;
  workspaceCleanup(
    workspaceId: string,
    target: WorkspaceCleanupTarget,
    pluginId?: string,
  ): Promise<WorkspaceCleanupResult>;
  pluginList(workspaceId: string): Promise<PluginView[]>;
  pluginUpdate(
    workspaceId: string,
    pluginId: string,
    patch: PluginUpdatePatch,
  ): Promise<PluginView>;
  pluginConfigGet(workspaceId: string, pluginId: string): Promise<PluginConfigInfo>;
  pluginConfigSet(
    workspaceId: string,
    pluginId: string,
    config: PluginConfig,
  ): Promise<PluginConfig>;
  pluginReadme(workspaceId: string, pluginId: string): Promise<PluginReadme | null>;
  pluginOpen(workspaceId: string, pluginId: string): Promise<PluginView>;
  pluginClose(workspaceId: string, pluginId: string): Promise<PluginView>;
  pluginDelete(workspaceId: string, pluginId: string): Promise<boolean>;
  pluginClone(workspaceId: string, pluginId: string, copyData?: boolean): Promise<PluginView>;
  pluginOpenSourceDir(workspaceId: string, pluginId: string): Promise<void>;
  pluginClearSiteData(workspaceId: string, pluginId: string): Promise<boolean>;
  pluginRunningList(workspaceId: string): Promise<RunningPluginView[]>;
  pluginWindowUpdate(
    workspaceId: string,
    pluginId: string,
    patch: WindowAppearancePatch,
  ): Promise<RunningPluginView>;
  pluginWindowSwitchMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode,
  ): Promise<PluginView>;
  pluginWindowCenter(workspaceId: string, pluginId: string): Promise<RunningPluginView>;
  pluginWindowDevtools(
    workspaceId: string,
    pluginId: string,
    open: boolean,
  ): Promise<RunningPluginView>;
  pluginImportPrepare(stagingId: string): Promise<PrepareStagingResult>;
  pluginImportCommit(workspaceId: string, stagingIds: string[]): Promise<ImportOutcomeView[]>;
  pluginImportClipboard(
    workspaceId: string,
    html: string,
    name?: string,
  ): Promise<ImportOutcomeView>;
  backupList(workspaceId?: string, pluginId?: string): Promise<PluginBackupView[]>;
  backupRestore(workspaceId: string, pluginId: string, name: string): Promise<boolean>;
  backupCleanup(
    workspaceId: string,
    pluginId: string,
    options: BackupCleanupOptions,
  ): Promise<BackupCleanupResult>;
  presetList(workspaceId: string): Promise<PresetView[]>;
  presetSave(workspaceId: string, preset: PresetInput): Promise<PresetView>;
  presetDelete(workspaceId: string, presetId: string): Promise<boolean>;
  presetOpen(workspaceId: string, presetId: string): Promise<PresetView>;
  presetReopenSlot(workspaceId: string, presetId: string, pluginId: string): Promise<PluginView>;
  dockGet(workspaceId: string): Promise<DockConfig>;
  dockSave(workspaceId: string, dock: DockConfig): Promise<DockConfig>;
  permissionGet(workspaceId: string, pluginId: string): Promise<PermissionInfo>;
  permissionListDirs(workspaceId: string, path: string): Promise<string[]>;
  permissionUpdate(
    workspaceId: string,
    pluginId: string,
    patch: PermissionUpdatePatch,
  ): Promise<AuthRecord>;
  permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void>;
  trashList(workspaceId: string): Promise<TrashListResult>;
  trashSoftDelete(workspaceId: string, path: string): Promise<TrashEntryView>;
  trashRestore(workspaceId: string, trashName: string): Promise<TrashEntryView>;
  trashPurge(workspaceId: string, trashName: string): Promise<boolean>;
  trashEmpty(workspaceId: string): Promise<number>;
  logQuery(params: LogQueryParams): Promise<LogQueryResult>;
  logExport(params: LogFilterParams): Promise<LogExportResult>;
  logCleanup(params: LogCleanupParams): Promise<LogCleanupResult>;
  cacheList(): Promise<CacheReportView>;
  cacheClean(stagingIds: string[], clearAll?: boolean): Promise<CacheCleanResult>;
  settingsGet(): Promise<GlobalSettings>;
  settingsSet(patch: SettingsPatch): Promise<GlobalSettings>;
  systemProxyGet(): Promise<string | null>;
  systemProxySet(proxy: string | null): Promise<string | null>;
  systemAutostartGet(): Promise<boolean>;
  systemAutostartSet(enabled: boolean): Promise<boolean>;
  sourceMountList(): Promise<MountSourceView[]>;
  sourceMountRegister(path: string): Promise<MountSourceView>;
  sourceMountRescan(sourceId: string): Promise<MountSourceView>;
  sourceMountRemove(sourceId: string): Promise<boolean>;
  languageGet(): Promise<UiLanguage | null>;
  languageSet(language: UiLanguage): Promise<UiLanguage>;
  uiSetLabels(labels: UiLabels): Promise<void>;
  uiOpenDevtools(windowLabel: string): Promise<void>;
  dialogPickDirectory(title?: string): Promise<string | null>;
  dialogNativeAlert(
    title: string,
    message: string,
    level?: "info" | "warning" | "error",
  ): Promise<void>;
  notifyAck(notificationId: string, action: NotifyAckAction): Promise<void>;
  confirmRespond(requestId: string, confirmed: boolean): Promise<boolean>;
  faultResolve(faultId: string, action: PluginFaultAction): Promise<boolean>;
  authDismiss(): Promise<void>;
  onPush(handler: HostPushHandler): void;
}

/// 工作区列表返回解包形状。
export interface WorkspaceListResult {
  workspaces: WorkspaceView[];
}

/// 单个工作区返回解包形状。
export interface WorkspaceResult {
  workspace: WorkspaceView;
}

/// 插件列表返回解包形状。
export interface PluginListResult {
  plugins: PluginView[];
}

/// 单个插件返回解包形状。
export interface PluginResult {
  plugin: PluginView;
}

/// 运行中插件列表返回解包形状。
export interface RunningPluginListResult {
  plugins: RunningPluginView[];
}

/// 单个运行中插件返回解包形状。
export interface RunningPluginResult {
  plugin: RunningPluginView;
}

/// 分屏预设列表返回解包形状。
export interface PresetListResult {
  presets: PresetView[];
}

/// 单个分屏预设返回解包形状。
export interface PresetResult {
  preset: PresetView;
}

/// 删除分屏预设返回解包形状。
export interface PresetDeleteResult {
  removed: boolean;
}

/// 程序坞配置返回解包形状。
export interface DockResult {
  dock: DockConfig;
}

/// 批量导入返回解包形状。
export interface ImportStagingResult {
  outcomes: ImportOutcomeView[];
}

/// 剪贴板导入返回解包形状。
export interface ImportClipboardResult {
  outcome: ImportOutcomeView;
}

/// 回收站条目返回解包形状。
export interface TrashEntryResult {
  entry: TrashEntryView;
}

/// 回收站清除单个条目返回解包形状。
export interface TrashPurgeResult {
  removed: boolean;
}

/// 回收站清空返回解包形状。
export interface TrashEmptyResult {
  removed: number;
}

/// 权限记录返回解包形状。
export interface PermissionRecordResult {
  record: AuthRecord;
}

/// 目录列表返回解包形状。
export interface PermissionDirsResult {
  dirs: string[];
}

/// 数据报告返回解包形状。
export interface WorkspaceDataReportResult {
  report: WorkspaceDataView;
}

/// 残留报告返回解包形状。
export interface ResidualReportResult {
  report: ResidualReportView;
}

/// 插件配置读取返回解包形状。
export interface PluginConfigResult {
  config: PluginConfig;
  schema: JsonValue;
}

/// 插件配置保存返回解包形状。
export interface PluginConfigSaveResult {
  config: PluginConfig;
}

/// 插件说明书返回解包形状。
export interface PluginReadmeResult {
  readme: PluginReadme | null;
}

/// 删除插件返回解包形状。
export interface PluginDeleteResult {
  removed: boolean;
}

/// 清除站点数据返回解包形状。
export interface SiteDataClearResult {
  cleared: boolean;
}

/// 全局设置返回解包形状。
export interface SettingsResult {
  settings: GlobalSettings;
}

/// 当前语言查询返回解包形状；尚未设置时为 null。
export interface LanguageResult {
  language: UiLanguage | null;
}

/// 挂载源列表返回解包形状。
export interface MountSourceListResult {
  sources: MountSourceView[];
}

/// 单个挂载源返回解包形状。
export interface MountSourceResult {
  source: MountSourceView;
}

/// 移除挂载源返回解包形状。
export interface MountSourceRemoveResult {
  removed: boolean;
}

/// 目录选择返回解包形状。
export interface PickDirectoryResult {
  path: string | null;
}

/// 网络代理读取/设置返回解包形状。
export interface ProxyResult {
  proxy: string | null;
}

/// 开机自启读取/设置返回解包形状。
export interface AutostartResult {
  enabled: boolean;
}

/// 缓存报告返回解包形状。
export interface CacheReportResult {
  report: CacheReportView;
}

/// 确认应答返回解包形状。
export interface ConfirmRespondResult {
  resolved: boolean;
}

/// 故障处理返回解包形状。
export interface FaultResolveResult {
  resolved: boolean;
}
