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
import type { PluginBackupView } from "@shared/types/PluginBackupView";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginPermissions } from "@shared/types/PluginPermissions";
import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import type { PluginMode } from "@shared/types/PluginMode";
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

/// 工作区偏好补丁：只包含需要更新的字段。
export interface WorkspacePreferencesPatch {
  clear_auth_on_update?: boolean;
  external_editor?: ExternalEditor;
}

/// Solo/Weblet 窗口外观局部更新：只包含需要修改的字段，background_color 传 null 清空。
export interface WindowAppearancePatch {
  always_on_top?: boolean;
  click_through?: boolean;
  frame?: boolean;
  opacity?: number;
  background_color?: string | null;
}

/// 宿主推送事件名：与 Rust 侧 `broadcast_host_event` 的已知事件保持一致。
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

/// 宿主 API 方法表：全部经由 @host-api 强类型封装，禁止视图层裸写 WS 调用。
export interface HostApi {
  listWorkspaces(): Promise<WorkspaceView[]>;
  registerWorkspace(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  openWorkspace(workspaceId: string): Promise<WorkspaceView>;
  closeWorkspace(workspaceId: string): Promise<WorkspaceView>;
  setWorkspaceOpenOnStartup(workspaceId: string, openOnStartup: boolean): Promise<WorkspaceView>;
  renameWorkspace(workspaceId: string, name: string): Promise<WorkspaceView>;
  unregisterWorkspace(workspaceId: string): Promise<WorkspaceView>;
  moveWorkspace(workspaceId: string, path: string): Promise<WorkspaceView>;
  relocateWorkspace(workspaceId: string, path: string): Promise<WorkspaceView>;
  reorderWorkspaces(workspaceIds: string[]): Promise<WorkspaceView[]>;
  openWorkspaceDir(workspaceId: string): Promise<void>;
  updateWorkspacePreferences(
    workspaceId: string,
    patch: WorkspacePreferencesPatch,
  ): Promise<WorkspaceView>;
  openWorkspaceEditor(workspaceId: string): Promise<void>;
  getProxy(): Promise<string | null>;
  setProxy(proxy: string | null): Promise<string | null>;
  getAutostart(): Promise<boolean>;
  setAutostart(enabled: boolean): Promise<boolean>;
  listPlugins(workspaceId: string): Promise<PluginView[]>;
  setPluginFavorite(workspaceId: string, pluginId: string, favorited: boolean): Promise<PluginView>;
  setPluginEnabled(workspaceId: string, pluginId: string, enabled: boolean): Promise<PluginView>;
  setPluginAutoReload(
    workspaceId: string,
    pluginId: string,
    autoReload: boolean,
  ): Promise<PluginView>;
  setPluginNavbar(workspaceId: string, pluginId: string, navbar: boolean): Promise<PluginView>;
  setPluginOpenWithWorkspace(
    workspaceId: string,
    pluginId: string,
    openWithWorkspace: boolean,
  ): Promise<PluginView>;
  setPluginDefaultMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode | null,
  ): Promise<PluginView>;
  getPluginConfig(workspaceId: string, pluginId: string): Promise<PluginConfigInfo>;
  setPluginConfig(
    workspaceId: string,
    pluginId: string,
    config: PluginConfig,
  ): Promise<PluginConfig>;
  getPluginReadme(workspaceId: string, pluginId: string): Promise<PluginReadme | null>;
  deletePlugin(workspaceId: string, pluginId: string): Promise<boolean>;
  openPluginSourceDir(workspaceId: string, pluginId: string): Promise<void>;
  listBackups(workspaceId?: string, pluginId?: string): Promise<PluginBackupView[]>;
  restoreBackup(workspaceId: string, pluginId: string, name: string): Promise<boolean>;
  cleanupBackups(
    workspaceId: string,
    pluginId: string,
    options: BackupCleanupOptions,
  ): Promise<BackupCleanupResult>;
  clearPluginSiteData(workspaceId: string, pluginId: string): Promise<boolean>;
  openPlugin(workspaceId: string, pluginId: string): Promise<PluginView>;
  closePlugin(workspaceId: string, pluginId: string): Promise<PluginView>;
  clonePlugin(workspaceId: string, pluginId: string, copyData?: boolean): Promise<PluginView>;
  listRunningPlugins(workspaceId: string): Promise<RunningPluginView[]>;
  setWindowAppearance(
    workspaceId: string,
    pluginId: string,
    patch: WindowAppearancePatch,
  ): Promise<RunningPluginView>;
  switchPluginMode(workspaceId: string, pluginId: string, mode: PluginMode): Promise<PluginView>;
  centerPluginWindow(workspaceId: string, pluginId: string): Promise<RunningPluginView>;
  setWindowDevtools(
    workspaceId: string,
    pluginId: string,
    open: boolean,
  ): Promise<RunningPluginView>;
  listPresets(workspaceId: string): Promise<PresetView[]>;
  savePreset(workspaceId: string, preset: PresetInput): Promise<PresetView>;
  deletePreset(workspaceId: string, presetId: string): Promise<boolean>;
  openPreset(workspaceId: string, presetId: string): Promise<PresetView>;
  reopenPresetSlot(workspaceId: string, presetId: string, pluginId: string): Promise<PluginView>;
  getDock(workspaceId: string): Promise<DockConfig>;
  saveDock(workspaceId: string, dock: DockConfig): Promise<DockConfig>;
  prepareStaging(stagingId: string): Promise<PrepareStagingResult>;
  importStaging(workspaceId: string, stagingIds: string[]): Promise<ImportOutcomeView[]>;
  importClipboard(workspaceId: string, html: string, name?: string): Promise<ImportOutcomeView>;
  listTrash(workspaceId: string): Promise<TrashListResult>;
  softDeleteToTrash(workspaceId: string, path: string): Promise<TrashEntryView>;
  restoreTrash(workspaceId: string, trashName: string): Promise<TrashEntryView>;
  purgeTrash(workspaceId: string, trashName: string): Promise<boolean>;
  emptyTrash(workspaceId: string): Promise<number>;
  getPermission(workspaceId: string, pluginId: string): Promise<PermissionInfo>;
  setPermissionNetwork(
    workspaceId: string,
    pluginId: string,
    host: string,
    allowed: boolean,
  ): Promise<AuthRecord>;
  setPermissionWorkspace(
    workspaceId: string,
    pluginId: string,
    access: "read" | "write",
    path: string,
    allowed: boolean,
  ): Promise<AuthRecord>;
  setPermissionQuota(workspaceId: string, pluginId: string, quotaMb: number): Promise<AuthRecord>;
  listWorkspaceDirectories(workspaceId: string, path: string): Promise<string[]>;
  nativeAlert(title: string, message: string, level?: "info" | "warning" | "error"): Promise<void>;
  getWorkspaceDataReport(workspaceId: string): Promise<WorkspaceDataView>;
  listResiduals(workspaceId: string): Promise<ResidualReportView>;
  resetPluginConfig(workspaceId: string, pluginId: string): Promise<number>;
  deletePluginStorage(workspaceId: string, pluginId: string): Promise<number>;
  clearPluginAuth(workspaceId: string, pluginId: string): Promise<number>;
  cleanupResiduals(workspaceId: string): Promise<{ freed_bytes: number; plugin_count: number }>;
  queryLogs(params: LogQueryParams): Promise<LogQueryResult>;
  exportLogs(params: LogFilterParams): Promise<LogExportResult>;
  cleanupLogs(params: LogCleanupParams): Promise<LogCleanupResult>;
  listCache(): Promise<CacheReportView>;
  cleanCache(stagingIds: string[], clearAll?: boolean): Promise<CacheCleanResult>;
  getSettings(): Promise<GlobalSettings>;
  setSettings(patch: SettingsPatch): Promise<GlobalSettings>;
  getLanguage(): Promise<UiLanguage | null>;
  setLanguage(language: UiLanguage): Promise<UiLanguage>;
  setUiLabels(labels: UiLabels): Promise<void>;
  listMountSources(): Promise<MountSourceView[]>;
  registerMountSource(path: string): Promise<MountSourceView>;
  rescanMountSource(sourceId: string): Promise<MountSourceView>;
  removeMountSource(sourceId: string): Promise<boolean>;
  notifyClick(notificationId: string): Promise<void>;
  notifyDismiss(notificationId: string): Promise<void>;
  confirmRespond(requestId: string, confirmed: boolean): Promise<boolean>;
  resolvePluginFault(faultId: string, action: PluginFaultAction): Promise<boolean>;
  permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void>;
  dismissAuth(): Promise<void>;
  openDevtools(windowLabel: string): Promise<void>;
  pickDirectory(title?: string): Promise<string | null>;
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

/// 释放字节数返回解包形状。
export interface FreedBytesResult {
  freed_bytes: number;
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
