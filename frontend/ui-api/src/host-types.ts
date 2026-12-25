// 宿主 API 类型定义：按资源划分的命名空间接口、公开入参别名与推送类型。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { BackupCleanupResult } from "@cogx/shared/types/BackupCleanupResult";
import type { BackupKind } from "@cogx/shared/types/BackupKind";
import type { BackupView } from "@cogx/shared/types/BackupView";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { ImportOutcomeView } from "@cogx/shared/types/ImportOutcomeView";
import type { ImportPathOutcomeView } from "@cogx/shared/types/ImportPathOutcomeView";
import type { LogCleanupResult } from "@cogx/shared/types/LogCleanupResult";
import type { LogExportResult } from "@cogx/shared/types/LogExportResult";
import type { LogQueryResult } from "@cogx/shared/types/LogQueryResult";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { NotifyAckAction } from "@cogx/shared/types/NotifyAckAction";
import type { PermissionRecordView } from "@cogx/shared/types/PermissionRecordView";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginFaultAction } from "@cogx/shared/types/PluginFaultAction";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { ResidualReportView } from "@cogx/shared/types/ResidualReportView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { TrashEntryView } from "@cogx/shared/types/TrashEntryView";
import type { TrashListView } from "@cogx/shared/types/TrashListView";
import type { UiLabels } from "@cogx/shared/types/UiLabels";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { UiView } from "@cogx/shared/types/UiView";
import type { WorkspaceDataView } from "@cogx/shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type {
  CacheCleanResult,
  PluginDetailResult,
  PrepareStagingResult,
  UiDetailResult,
  WorkspaceCleanupResult,
} from "@cogx/ui-api/host-wire";

export type { PluginDetailResult, UiDetailResult } from "@cogx/ui-api/host-wire";

/// 日志筛选条件：类型、级别、工作区与插件。
export interface LogFilterParams {
  log_type?: string;
  levels?: string[];
  workspace_id?: string;
  plugin_id?: string;
}

/// 日志分页查询参数：筛选条件加页码与每页条数。
export interface LogListQuery extends LogFilterParams {
  page?: number;
  page_size?: number;
}

/// 日志清理参数：日志类型与日期范围。
export interface LogCleanupQuery {
  log_type?: string;
  before_date?: string;
  from_date?: string;
  to_date?: string;
}

/// 全局设置补丁：只包含需要更新的字段；network_proxy 传 null 清除代理。
export interface SettingsPatch {
  startup_mode?: import("@cogx/shared/types/StartupMode").StartupMode;
  batch_startup_enabled?: boolean;
  exit_mode?: import("@cogx/shared/types/ExitMode").ExitMode;
  network_proxy?: string | null;
}

/// 插件更新补丁：只包含需要更新的字段；default_mode 传 null 清空默认形态覆盖。
export interface PluginUpdatePatch {
  favorited?: boolean;
  enabled?: boolean;
  auto_reload?: boolean;
  navbar?: boolean;
  open_with_workspace?: boolean;
  default_mode?: PluginMode | null;
  clear_default_mode?: boolean;
}

/// 备份清理参数：保留条数与过期天数至少给一项。
export interface BackupCleanupOptions {
  keep_count?: number;
  older_than_days?: number;
}

/// 备份列表查询条件：按工作区、类别与目标标识过滤。
export interface BackupListQuery {
  workspaceId?: string;
  kind?: BackupKind;
  targetId?: string;
}

/// 备份操作目标：插件备份需要工作区，主题备份省略工作区表示全局主题。
export interface BackupTarget {
  kind: BackupKind;
  workspaceId?: string;
  targetId: string;
}

/// 工作区更新补丁：只包含需要更新的字段，至少给一项。
export interface WorkspaceUpdatePatch {
  name?: string;
  open_on_startup?: boolean;
  clear_auth_on_update?: boolean;
  external_editor?: import("@cogx/shared/types/ExternalEditor").ExternalEditor;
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
export interface PermissionUpdatePatch {
  network?: { host: string; allowed: boolean };
  workspace?: { access: string; path: string; allowed: boolean };
  csp?: { static: boolean };
  quota_mb?: number;
}

/// 宿主推送事件名：与 ui-api 文档列出的事件保持一致。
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
  | "plugin-rate-limit"
  | "theme-changed";

/// 宿主推送处理函数：事件名收窄为已知事件，负载仍按各事件约定读取 JSON 字段。
export type HostPushHandler = (event: HostPushEvent, data: JsonValue) => void;

/// 工作区域 API。
export interface WorkspaceApi {
  list(): Promise<WorkspaceView[]>;
  detail(workspaceId: string): Promise<WorkspaceView>;
  create(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  set(workspaceId: string, patch: WorkspaceUpdatePatch): Promise<WorkspaceView>;
  open(workspaceId: string): Promise<WorkspaceView>;
  close(workspaceId: string): Promise<WorkspaceView>;
  delete(workspaceId: string): Promise<void>;
  move(workspaceId: string, path: string): Promise<WorkspaceView>;
  relocate(workspaceId: string, path: string): Promise<WorkspaceView>;
  reorder(workspaceIds: string[]): Promise<WorkspaceView[]>;
  openDir(workspaceId: string): Promise<void>;
  openEditor(workspaceId: string): Promise<void>;
}

/// 数据管理域 API。
export interface DataReportOptions {
  /// 是否把本次占用写入 usage 快照日志；默认 false。
  recordUsage?: boolean;
}

export interface DataApi {
  report(workspaceId: string, options?: DataReportOptions): Promise<WorkspaceDataView>;
  residuals(workspaceId: string): Promise<ResidualReportView>;
  cleanup(
    workspaceId: string,
    target: import("@cogx/shared/types/WorkspaceCleanupTarget").WorkspaceCleanupTarget,
    pluginId?: string,
  ): Promise<WorkspaceCleanupResult>;
  clearSiteData(workspaceId: string, pluginId: string): Promise<boolean>;
}

/// 插件配置子域 API。
export interface PluginConfigApi {
  get(workspaceId: string, pluginId: string): Promise<PluginConfig>;
  set(workspaceId: string, pluginId: string, config: PluginConfig): Promise<PluginConfig>;
}

/// 插件导入子域 API。
export interface PluginImportApi {
  prepare(stagingId: string): Promise<PrepareStagingResult>;
  fromPaths(paths: string[]): Promise<ImportPathOutcomeView[]>;
  commit(workspaceId: string, stagingIds: string[]): Promise<ImportOutcomeView[]>;
  clipboard(workspaceId: string, html: string, name?: string): Promise<ImportOutcomeView>;
}

/// 插件运行窗口子域 API。
export interface PluginRuntimeWindowApi {
  set(
    workspaceId: string,
    pluginId: string,
    patch: WindowAppearancePatch,
  ): Promise<RunningPluginView>;
  switchMode(workspaceId: string, pluginId: string, mode: PluginMode): Promise<void>;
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
  detail(workspaceId: string, pluginId: string): Promise<PluginDetailResult>;
  set(workspaceId: string, pluginId: string, patch: PluginUpdatePatch): Promise<PluginView>;
  config: PluginConfigApi;
  open(workspaceId: string, pluginId: string): Promise<void>;
  close(workspaceId: string, pluginId: string): Promise<void>;
  delete(workspaceId: string, pluginId: string): Promise<boolean>;
  clone(workspaceId: string, pluginId: string, copyData?: boolean): Promise<PluginView>;
  openSourceDir(workspaceId: string, pluginId: string): Promise<void>;
  import: PluginImportApi;
  runtime: PluginRuntimeApi;
}

/// 备份域 API。
export interface BackupApi {
  list(query?: BackupListQuery): Promise<BackupView[]>;
  restore(target: BackupTarget, name: string): Promise<boolean>;
  cleanup(target: BackupTarget, options: BackupCleanupOptions): Promise<BackupCleanupResult>;
}

/// 分屏预设域 API。
export interface PresetApi {
  list(workspaceId: string): Promise<PresetView[]>;
  detail(workspaceId: string, presetId: string): Promise<PresetView>;
  set(workspaceId: string, preset: PresetInput): Promise<PresetView>;
  delete(workspaceId: string, presetId: string): Promise<boolean>;
  open(workspaceId: string, presetId: string): Promise<PresetView>;
  reopenSlot(workspaceId: string, presetId: string, pluginId: string): Promise<void>;
}

/// 程序坞域 API。
export interface DockApi {
  get(workspaceId: string): Promise<DockConfig>;
  set(workspaceId: string, dock: DockConfig): Promise<DockConfig>;
}

/// 授权域 API。
export interface PermissionApi {
  list(workspaceId: string): Promise<PermissionRecordView[]>;
  detail(workspaceId: string, pluginId: string): Promise<AuthRecord>;
  listDirs(workspaceId: string, path: string): Promise<string[]>;
  set(workspaceId: string, pluginId: string, patch: PermissionUpdatePatch): Promise<AuthRecord>;
}

/// 回收站域 API。
export interface TrashApi {
  list(workspaceId: string): Promise<TrashListView>;
  softDelete(workspaceId: string, path: string): Promise<TrashEntryView>;
  restore(workspaceId: string, trashName: string): Promise<TrashEntryView>;
  purge(workspaceId: string, trashName: string): Promise<boolean>;
  empty(workspaceId: string): Promise<number>;
}

/// 日志域 API。
export interface LogApi {
  list(params: LogListQuery): Promise<LogQueryResult>;
  export(params: LogFilterParams): Promise<LogExportResult>;
  cleanup(params: LogCleanupQuery): Promise<LogCleanupResult>;
}

/// 缓存域 API。
export interface CacheApi {
  list(): Promise<CacheListView>;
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

/// 宿主界面语言子域 API。
export interface UiLanguageApi {
  get(): Promise<UiLanguage | null>;
  set(language: UiLanguage): Promise<UiLanguage>;
}

/// 宿主界面域 API。
export interface UiApi {
  language: UiLanguageApi;
  labels: { set(labels: UiLabels): Promise<void> };
  devtools: { open(windowLabel: string): Promise<void> };
  list(): Promise<UiView[]>;
  detail(uiId: string): Promise<UiDetailResult>;
  set(uiId: string): Promise<void>;
}

/// 主题时间表子域 API。
export interface ThemeScheduleApi {
  get(workspaceId?: string): Promise<ThemeScheduleConfig>;
  set(schedule: ThemeScheduleConfig, workspaceId?: string): Promise<ThemeScheduleConfig>;
}

/// 主题域 API。
export interface ThemeApi {
  list(workspaceId?: string): Promise<ThemeView[]>;
  detail(
    themeId: string,
    workspaceId?: string,
  ): Promise<{ theme: ThemeView; readme: PluginReadme | null }>;
  set(theme: string, workspaceId?: string): Promise<void>;
  schedule: ThemeScheduleApi;
  clone(workspaceId: string, themeId: string): Promise<ThemeView>;
  delete(themeId: string, workspaceId?: string): Promise<void>;
}

/// 对话框与弹窗回调域 API。
export interface DialogApi {
  pickDirectory(title?: string): Promise<string | null>;
  pickFiles(title?: string, extensions?: string[]): Promise<string[]>;
  nativeAlert(title: string, message: string, level?: "info" | "warning" | "error"): Promise<void>;
  notifyAck(notificationId: string, action: NotifyAckAction): Promise<void>;
  confirmRespond(requestId: string, confirmed: boolean): Promise<boolean>;
  faultResolve(faultId: string, action: PluginFaultAction): Promise<boolean>;
  authDismiss(): Promise<void>;
  permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void>;
}

/// 宿主 API 根对象：按资源分命名空间，wire 方法名与 `ui-api.md` 一一对应。
export interface HostApi {
  file: import("@cogx/ui-api/api/file").FileApi;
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
  theme: ThemeApi;
  dialog: DialogApi;
  onPush(handler: HostPushHandler): void;
}
