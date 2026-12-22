// 宿主 API 类型定义：按 Rust 域划分的命名空间接口、参数别名与 wire 结果形状，字段保持 snake_case。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { BackupCleanupResult } from "@shared/types/BackupCleanupResult";
import type { CacheReportView } from "@shared/types/CacheReportView";
import type { DockConfig } from "@shared/types/DockConfig";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { LogCleanupResult } from "@shared/types/LogCleanupResult";
import type { LogExportResult } from "@shared/types/LogExportResult";
import type { LogQueryResult } from "@shared/types/LogQueryResult";
import type { MountSourceView } from "@shared/types/MountSourceView";
import type { NotifyAckAction } from "@shared/types/NotifyAckAction";
import type { PermissionNetworkPatch } from "@shared/types/PermissionNetworkPatch";
import type { PermissionUpdateParams } from "@shared/types/PermissionUpdateParams";
import type { PermissionWorkspacePatch } from "@shared/types/PermissionWorkspacePatch";
import type { PluginBackupView } from "@shared/types/PluginBackupView";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginPermissions } from "@shared/types/PluginPermissions";
import type { PluginReadme } from "@shared/types/PluginReadme";
import type { PluginUpdatePatch as PluginUpdatePatchWire } from "@shared/types/PluginUpdatePatch";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetInput } from "@shared/types/PresetInput";
import type { PresetView } from "@shared/types/PresetView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { SettingsSetParams } from "@shared/types/SettingsSetParams";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { UiLabels } from "@shared/types/UiLabels";
import type { UiLanguage } from "@shared/types/UiLanguage";
import type { WorkspaceCleanupTarget } from "@shared/types/WorkspaceCleanupTarget";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceUpdateParams } from "@shared/types/WorkspaceUpdateParams";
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

/// 全局设置补丁：只包含需要更新的字段；network_proxy 传 null 清除代理。
export type SettingsPatch = Partial<SettingsSetParams>;

/// 插件更新补丁：只包含需要更新的字段；default_mode 传 null 清空默认形态覆盖。
export type PluginUpdatePatch = Partial<PluginUpdatePatchWire>;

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
export type WorkspaceUpdatePatch = Partial<Omit<WorkspaceUpdateParams, "workspace_id">>;

/// 工作区清理结果：释放字节数与涉及的插件数。
export interface WorkspaceCleanupResult {
  freed_bytes: number;
  plugin_count: number;
}

/// Solo/Weblet 窗口外观局部更新：只包含需要修改的字段，background_color 传 null 清空。
export type WindowAppearancePatch = {
  always_on_top?: boolean;
  click_through?: boolean;
  frame?: boolean;
  opacity?: number;
  background_color?: string | null;
};

/// 授权更新补丁：只包含需要更新的项，可一次更新多项。
export type PermissionUpdatePatch = Partial<
  Omit<PermissionUpdateParams, "workspace_id" | "plugin_id">
>;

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

/// 工作区域 API。
export interface WorkspaceApi {
  list(): Promise<WorkspaceView[]>;
  register(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  update(workspaceId: string, patch: WorkspaceUpdatePatch): Promise<WorkspaceView>;
  open(workspaceId: string): Promise<WorkspaceView>;
  close(workspaceId: string): Promise<WorkspaceView>;
  unregister(workspaceId: string): Promise<WorkspaceView>;
  move(workspaceId: string, path: string): Promise<WorkspaceView>;
  relocate(workspaceId: string, path: string): Promise<WorkspaceView>;
  reorder(workspaceIds: string[]): Promise<WorkspaceView[]>;
  openDir(workspaceId: string): Promise<void>;
  openEditor(workspaceId: string): Promise<void>;
}

/// 数据管理域 API。
export interface DataApi {
  report(workspaceId: string): Promise<WorkspaceDataView>;
  residuals(workspaceId: string): Promise<ResidualReportView>;
  cleanup(
    workspaceId: string,
    target: WorkspaceCleanupTarget,
    pluginId?: string,
  ): Promise<WorkspaceCleanupResult>;
  clearSiteData(workspaceId: string, pluginId: string): Promise<boolean>;
}

/// 插件配置子域 API。
export interface PluginConfigApi {
  get(workspaceId: string, pluginId: string): Promise<PluginConfigInfo>;
  set(workspaceId: string, pluginId: string, config: PluginConfig): Promise<PluginConfig>;
}

/// 插件导入子域 API。
export interface PluginImportApi {
  prepare(stagingId: string): Promise<PrepareStagingResult>;
  commit(workspaceId: string, stagingIds: string[]): Promise<ImportOutcomeView[]>;
  clipboard(workspaceId: string, html: string, name?: string): Promise<ImportOutcomeView>;
}

/// 插件运行窗口子域 API。
export interface PluginRuntimeWindowApi {
  update(
    workspaceId: string,
    pluginId: string,
    patch: WindowAppearancePatch,
  ): Promise<RunningPluginView>;
  switchMode(workspaceId: string, pluginId: string, mode: PluginMode): Promise<PluginView>;
  center(workspaceId: string, pluginId: string): Promise<RunningPluginView>;
  devtools(workspaceId: string, pluginId: string, open: boolean): Promise<RunningPluginView>;
}

/// 插件运行实例子域 API。
export interface PluginRuntimeApi {
  list(workspaceId: string): Promise<RunningPluginView[]>;
  window: PluginRuntimeWindowApi;
}

/// 插件域 API。
export interface PluginApi {
  list(workspaceId: string): Promise<PluginView[]>;
  update(workspaceId: string, pluginId: string, patch: PluginUpdatePatch): Promise<PluginView>;
  config: PluginConfigApi;
  readme(workspaceId: string, pluginId: string): Promise<PluginReadme | null>;
  open(workspaceId: string, pluginId: string): Promise<PluginView>;
  close(workspaceId: string, pluginId: string): Promise<PluginView>;
  delete(workspaceId: string, pluginId: string): Promise<boolean>;
  clone(workspaceId: string, pluginId: string, copyData?: boolean): Promise<PluginView>;
  openSourceDir(workspaceId: string, pluginId: string): Promise<void>;
  import: PluginImportApi;
  runtime: PluginRuntimeApi;
}

/// 备份域 API。
export interface BackupApi {
  list(workspaceId?: string, pluginId?: string): Promise<PluginBackupView[]>;
  restore(workspaceId: string, pluginId: string, name: string): Promise<boolean>;
  cleanup(
    workspaceId: string,
    pluginId: string,
    options: BackupCleanupOptions,
  ): Promise<BackupCleanupResult>;
}

/// 分屏预设域 API。
export interface PresetApi {
  list(workspaceId: string): Promise<PresetView[]>;
  save(workspaceId: string, preset: PresetInput): Promise<PresetView>;
  delete(workspaceId: string, presetId: string): Promise<boolean>;
  open(workspaceId: string, presetId: string): Promise<PresetView>;
  reopenSlot(workspaceId: string, presetId: string, pluginId: string): Promise<PluginView>;
}

/// 程序坞域 API。
export interface DockApi {
  get(workspaceId: string): Promise<DockConfig>;
  save(workspaceId: string, dock: DockConfig): Promise<DockConfig>;
}

/// 授权域 API。
export interface PermissionApi {
  get(workspaceId: string, pluginId: string): Promise<PermissionInfo>;
  listDirs(workspaceId: string, path: string): Promise<string[]>;
  update(workspaceId: string, pluginId: string, patch: PermissionUpdatePatch): Promise<AuthRecord>;
}

/// 回收站域 API。
export interface TrashApi {
  list(workspaceId: string): Promise<TrashListResult>;
  softDelete(workspaceId: string, path: string): Promise<TrashEntryView>;
  restore(workspaceId: string, trashName: string): Promise<TrashEntryView>;
  purge(workspaceId: string, trashName: string): Promise<boolean>;
  empty(workspaceId: string): Promise<number>;
}

/// 日志域 API。
export interface LogApi {
  query(params: LogQueryParams): Promise<LogQueryResult>;
  export(params: LogFilterParams): Promise<LogExportResult>;
  cleanup(params: LogCleanupParams): Promise<LogCleanupResult>;
}

/// 缓存域 API。
export interface CacheApi {
  list(): Promise<CacheReportView>;
  clean(stagingIds: string[], clearAll?: boolean): Promise<CacheCleanResult>;
}

/// 全局设置域 API。
export interface SettingsApi {
  get(): Promise<GlobalSettings>;
  set(patch: SettingsPatch): Promise<GlobalSettings>;
}

/// 系统接入子域 API。
export interface SystemAutostartApi {
  get(): Promise<boolean>;
  set(enabled: boolean): Promise<boolean>;
}

/// 系统接入域 API。
export interface SystemApi {
  autostart: SystemAutostartApi;
}

/// 挂载源子域 API。
export interface SourceMountApi {
  list(): Promise<MountSourceView[]>;
  register(path: string): Promise<MountSourceView>;
  rescan(sourceId: string): Promise<MountSourceView>;
  remove(sourceId: string): Promise<boolean>;
}

/// 挂载源域 API。
export interface SourceApi {
  mount: SourceMountApi;
}

/// 宿主界面域 API。
export interface UiApi {
  getLanguage(): Promise<UiLanguage | null>;
  setLanguage(language: UiLanguage): Promise<UiLanguage>;
  setLabels(labels: UiLabels): Promise<void>;
  openDevtools(windowLabel: string): Promise<void>;
}

/// 对话框与弹窗回调域 API。
export interface DialogApi {
  pickDirectory(title?: string): Promise<string | null>;
  nativeAlert(title: string, message: string, level?: "info" | "warning" | "error"): Promise<void>;
  notifyAck(notificationId: string, action: NotifyAckAction): Promise<void>;
  confirmRespond(requestId: string, confirmed: boolean): Promise<boolean>;
  faultResolve(faultId: string, action: PluginFaultAction): Promise<boolean>;
  authDismiss(): Promise<void>;
  permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void>;
}

/// 宿主 API 根对象：按 Rust 域分命名空间，wire 方法名与 `host-api.md` 一一对应。
export interface HostApi {
  workspace: WorkspaceApi;
  data: DataApi;
  plugin: PluginApi;
  backup: BackupApi;
  preset: PresetApi;
  dock: DockApi;
  permission: PermissionApi;
  trash: TrashApi;
  log: LogApi;
  cache: CacheApi;
  settings: SettingsApi;
  system: SystemApi;
  source: SourceApi;
  ui: UiApi;
  dialog: DialogApi;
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

// 重新导出常用参数类型，供 api 实现文件直接引用。
export type {
  NotifyAckAction,
  PermissionNetworkPatch,
  PermissionWorkspacePatch,
  PluginConfig,
  PluginFaultAction,
  PluginMode,
  PluginPermissions,
  PluginReadme,
  UiLabels,
  UiLanguage,
  WorkspaceCleanupTarget,
};
