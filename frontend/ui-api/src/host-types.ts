// 宿主 API 类型定义：方法名、入参与返回值与 Rust 契约生成类型一一对应，全部使用 snake_case。

import type { AutostartResult } from "@cogx/shared/types/AutostartResult";
import type { BackupCleanupParams } from "@cogx/shared/types/BackupCleanupParams";
import type { BackupCleanupResult } from "@cogx/shared/types/BackupCleanupResult";
import type { BackupListParams } from "@cogx/shared/types/BackupListParams";
import type { BackupListResult } from "@cogx/shared/types/BackupListResult";
import type { BackupRestoreParams } from "@cogx/shared/types/BackupRestoreParams";
import type { BackupRestoreResult } from "@cogx/shared/types/BackupRestoreResult";
import type { CacheCleanParams } from "@cogx/shared/types/CacheCleanParams";
import type { CacheCleanResult } from "@cogx/shared/types/CacheCleanResult";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { DataClearSiteDataResult } from "@cogx/shared/types/DataClearSiteDataResult";
import type { DataCleanupResult } from "@cogx/shared/types/DataCleanupResult";
import type { DataReportParams } from "@cogx/shared/types/DataReportParams";
import type { DataReportResult } from "@cogx/shared/types/DataReportResult";
import type { DataResidualsResult } from "@cogx/shared/types/DataResidualsResult";
import type { DialogConfirmRespondParams } from "@cogx/shared/types/DialogConfirmRespondParams";
import type { DialogFaultResolveParams } from "@cogx/shared/types/DialogFaultResolveParams";
import type { DialogNativeAlertParams } from "@cogx/shared/types/DialogNativeAlertParams";
import type { DialogPermissionOpenCenterParams } from "@cogx/shared/types/DialogPermissionOpenCenterParams";
import type { DialogPickDirectoryParams } from "@cogx/shared/types/DialogPickDirectoryParams";
import type { DialogPickDirectoryResult } from "@cogx/shared/types/DialogPickDirectoryResult";
import type { DialogPickFilesParams } from "@cogx/shared/types/DialogPickFilesParams";
import type { DialogPickFilesResult } from "@cogx/shared/types/DialogPickFilesResult";
import type { DockResult } from "@cogx/shared/types/DockResult";
import type { DockSetParams } from "@cogx/shared/types/DockSetParams";
import type { LanguageResult } from "@cogx/shared/types/LanguageResult";
import type { LogCleanupParams } from "@cogx/shared/types/LogCleanupParams";
import type { LogCleanupResult } from "@cogx/shared/types/LogCleanupResult";
import type { LogExportParams } from "@cogx/shared/types/LogExportParams";
import type { LogExportResult } from "@cogx/shared/types/LogExportResult";
import type { LogListParams } from "@cogx/shared/types/LogListParams";
import type { LogQueryResult } from "@cogx/shared/types/LogQueryResult";
import type { MountSourceListResult } from "@cogx/shared/types/MountSourceListResult";
import type { MountSourceResult } from "@cogx/shared/types/MountSourceResult";
import type { NotifyAckParams } from "@cogx/shared/types/NotifyAckParams";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PermissionDirsResult } from "@cogx/shared/types/PermissionDirsResult";
import type { PermissionListDirsParams } from "@cogx/shared/types/PermissionListDirsParams";
import type { PermissionListResult } from "@cogx/shared/types/PermissionListResult";
import type { PermissionRecordResult } from "@cogx/shared/types/PermissionRecordResult";
import type { PermissionUpdateParams } from "@cogx/shared/types/PermissionUpdateParams";
import type { PluginCloneParams } from "@cogx/shared/types/PluginCloneParams";
import type { PluginConfigResult } from "@cogx/shared/types/PluginConfigResult";
import type { PluginConfigSetParams } from "@cogx/shared/types/PluginConfigSetParams";
import type { PluginDetailView } from "@cogx/shared/types/PluginDetailView";
import type { PluginImportClipboardParams } from "@cogx/shared/types/PluginImportClipboardParams";
import type { PluginImportClipboardResult } from "@cogx/shared/types/PluginImportClipboardResult";
import type { PluginImportCommitParams } from "@cogx/shared/types/PluginImportCommitParams";
import type { PluginImportCommitResult } from "@cogx/shared/types/PluginImportCommitResult";
import type { PluginImportFromPathsParams } from "@cogx/shared/types/PluginImportFromPathsParams";
import type { PluginImportFromPathsResult } from "@cogx/shared/types/PluginImportFromPathsResult";
import type { PluginImportPrepareParams } from "@cogx/shared/types/PluginImportPrepareParams";
import type { PluginImportPrepareResult } from "@cogx/shared/types/PluginImportPrepareResult";
import type { PluginListResult } from "@cogx/shared/types/PluginListResult";
import type { PluginResult } from "@cogx/shared/types/PluginResult";
import type { PluginRuntimeListResult } from "@cogx/shared/types/PluginRuntimeListResult";
import type { PluginRuntimeResult } from "@cogx/shared/types/PluginRuntimeResult";
import type { PluginRuntimeWindowDevtoolsParams } from "@cogx/shared/types/PluginRuntimeWindowDevtoolsParams";
import type { PluginRuntimeWindowModeParams } from "@cogx/shared/types/PluginRuntimeWindowModeParams";
import type { PluginScopedParams } from "@cogx/shared/types/PluginScopedParams";
import type { PluginUpdateParams } from "@cogx/shared/types/PluginUpdateParams";
import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import type { PresetListResult } from "@cogx/shared/types/PresetListResult";
import type { PresetResult } from "@cogx/shared/types/PresetResult";
import type { PresetSetParams } from "@cogx/shared/types/PresetSetParams";
import type { PresetSlotParams } from "@cogx/shared/types/PresetSlotParams";
import type { PresetTargetParams } from "@cogx/shared/types/PresetTargetParams";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { ResolvedResult } from "@cogx/shared/types/ResolvedResult";
import type { SettingsResult } from "@cogx/shared/types/SettingsResult";
import type { SettingsSetParams } from "@cogx/shared/types/SettingsSetParams";
import type { SourceMountIdParams } from "@cogx/shared/types/SourceMountIdParams";
import type { SourceMountRegisterParams } from "@cogx/shared/types/SourceMountRegisterParams";
import type { SystemAutostartSetParams } from "@cogx/shared/types/SystemAutostartSetParams";
import type { ThemeCloneParams } from "@cogx/shared/types/ThemeCloneParams";
import type { ThemeDeleteParams } from "@cogx/shared/types/ThemeDeleteParams";
import type { ThemeDetailParams } from "@cogx/shared/types/ThemeDetailParams";
import type { ThemeDetailView } from "@cogx/shared/types/ThemeDetailView";
import type { ThemeListParams } from "@cogx/shared/types/ThemeListParams";
import type { ThemeListResult } from "@cogx/shared/types/ThemeListResult";
import type { ThemeResult } from "@cogx/shared/types/ThemeResult";
import type { ThemeScheduleGetParams } from "@cogx/shared/types/ThemeScheduleGetParams";
import type { ThemeScheduleResult } from "@cogx/shared/types/ThemeScheduleResult";
import type { ThemeScheduleSetParams } from "@cogx/shared/types/ThemeScheduleSetParams";
import type { ThemeSetParams } from "@cogx/shared/types/ThemeSetParams";
import type { TrashEmptyResult } from "@cogx/shared/types/TrashEmptyResult";
import type { TrashEntryParams } from "@cogx/shared/types/TrashEntryParams";
import type { TrashEntryResult } from "@cogx/shared/types/TrashEntryResult";
import type { TrashListView } from "@cogx/shared/types/TrashListView";
import type { TrashSoftDeleteParams } from "@cogx/shared/types/TrashSoftDeleteParams";
import type { UiDetailParams } from "@cogx/shared/types/UiDetailParams";
import type { UiDetailView } from "@cogx/shared/types/UiDetailView";
import type { UiDevtoolsOpenParams } from "@cogx/shared/types/UiDevtoolsOpenParams";
import type { UiLanguageSetParams } from "@cogx/shared/types/UiLanguageSetParams";
import type { UiListResult } from "@cogx/shared/types/UiListResult";
import type { UiSetParams } from "@cogx/shared/types/UiSetParams";
import type { WorkspaceCleanupParams } from "@cogx/shared/types/WorkspaceCleanupParams";
import type { WorkspaceCreateParams } from "@cogx/shared/types/WorkspaceCreateParams";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { WorkspaceListResult } from "@cogx/shared/types/WorkspaceListResult";
import type { WorkspacePathParams } from "@cogx/shared/types/WorkspacePathParams";
import type { WorkspaceReorderParams } from "@cogx/shared/types/WorkspaceReorderParams";
import type { WorkspaceResult } from "@cogx/shared/types/WorkspaceResult";
import type { WorkspaceUpdateParams } from "@cogx/shared/types/WorkspaceUpdateParams";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 宿主推送事件名：与 Rust 实际广播的事件保持一致。
export const HOST_PUSH_EVENTS = [
  "workspaces-changed",
  "plugins-changed",
  "presets-changed",
  "dock-changed",
  "preset-focus",
  "settings-open",
  "permissions-changed",
  "import-progress",
  "language-changed",
  "plugin-rate-limit",
  "theme-changed",
] as const;

/// 宿主推送事件名联合类型。
export type HostPushEvent = (typeof HOST_PUSH_EVENTS)[number];

/// 宿主推送处理函数：事件名收窄为已知事件，负载由调用方按事件约定读取 JSON 字段。
export type HostPushHandler = (event: HostPushEvent, data: JsonValue) => void;

/// 文件上传进度：已上传字节与总字节。
export interface FileUploadProgress {
  loaded: number;
  total: number;
}

/// 文件上传错误文案：由调用方传入本地化文本，缺省使用英文兜底。
export interface FileUploadMessages {
  cancelled: string;
  requestFailed: string;
  badResponse: string;
  missingStaging: string;
  beginFailed: string;
  failedStatus: (status: number) => string;
}

/// 文件上传选项：进度回调、中止信号与可选错误文案。
export interface FileUploadOptions {
  onProgress?: (progress: FileUploadProgress) => void;
  signal?: AbortSignal;
  messages?: Partial<FileUploadMessages>;
}

/// `file.upload_single` 入参。
export interface FileUploadSingleParams {
  file: File;
  kind: "zip" | "html";
  options?: FileUploadOptions;
}

/// `file.begin_directory` 入参。
export interface FileBeginDirectoryParams {
  name: string;
  options?: FileUploadOptions;
}

/// `file.put_directory_file` 入参。
export interface FilePutDirectoryFileParams {
  staging_id: string;
  path: string;
  file: File;
  options?: FileUploadOptions;
}

/// 文件传输域 API：宿主域 HTTP 上传端点，不走 WS 请求信封。
export interface FileApi {
  upload_single(params: FileUploadSingleParams): Promise<string>;
  begin_directory(params: FileBeginDirectoryParams): Promise<string>;
  put_directory_file(params: FilePutDirectoryFileParams): Promise<void>;
}

/// 工作区域 API：方法名与 wire 的 workspace.* 一一对应。
export interface WorkspaceApi {
  list(): Promise<WorkspaceListResult>;
  detail(params: WorkspaceIdParams): Promise<WorkspaceResult>;
  create(params: WorkspaceCreateParams): Promise<WorkspaceResult>;
  set(params: WorkspaceUpdateParams): Promise<WorkspaceResult>;
  delete(params: WorkspaceIdParams): Promise<OkResult>;
  open(params: WorkspaceIdParams): Promise<WorkspaceResult>;
  close(params: WorkspaceIdParams): Promise<WorkspaceResult>;
  move(params: WorkspacePathParams): Promise<WorkspaceResult>;
  relocate(params: WorkspacePathParams): Promise<WorkspaceResult>;
  reorder(params: WorkspaceReorderParams): Promise<WorkspaceListResult>;
  open_dir(params: WorkspaceIdParams): Promise<OkResult>;
  open_editor(params: WorkspaceIdParams): Promise<OkResult>;
}

/// 数据管理域 API：方法名与 wire 的 data.* 一一对应。
export interface DataApi {
  report(params: DataReportParams): Promise<DataReportResult>;
  residuals(params: WorkspaceIdParams): Promise<DataResidualsResult>;
  cleanup(params: WorkspaceCleanupParams): Promise<DataCleanupResult>;
  clear_site_data(params: PluginScopedParams): Promise<DataClearSiteDataResult>;
}

/// 插件配置子域 API。
export interface PluginConfigApi {
  get(params: PluginScopedParams): Promise<PluginConfigResult>;
  set(params: PluginConfigSetParams): Promise<PluginConfigResult>;
}

/// 插件导入子域 API。
export interface PluginImportApi {
  prepare(params: PluginImportPrepareParams): Promise<PluginImportPrepareResult>;
  commit(params: PluginImportCommitParams): Promise<PluginImportCommitResult>;
  clipboard(params: PluginImportClipboardParams): Promise<PluginImportClipboardResult>;
  from_paths(params: PluginImportFromPathsParams): Promise<PluginImportFromPathsResult>;
}

/// 插件运行窗口子域 API。
export interface PluginRuntimeWindowApi {
  set(params: PluginWindowUpdateParams): Promise<PluginRuntimeResult>;
  switch_mode(params: PluginRuntimeWindowModeParams): Promise<OkResult>;
  center(params: PluginScopedParams): Promise<PluginRuntimeResult>;
  devtools(params: PluginRuntimeWindowDevtoolsParams): Promise<PluginRuntimeResult>;
}

/// 插件运行实例子域 API。
export interface PluginRuntimeApi {
  list(params: WorkspaceIdParams): Promise<PluginRuntimeListResult>;
  window: PluginRuntimeWindowApi;
}

/// 插件域 API：方法名与 wire 的 plugin.* 一一对应。
export interface PluginApi {
  list(params: WorkspaceIdParams): Promise<PluginListResult>;
  detail(params: PluginScopedParams): Promise<PluginDetailView>;
  set(params: PluginUpdateParams): Promise<PluginResult>;
  config: PluginConfigApi;
  open(params: PluginScopedParams): Promise<OkResult>;
  close(params: PluginScopedParams): Promise<OkResult>;
  delete(params: PluginScopedParams): Promise<RemovedResult>;
  clone(params: PluginCloneParams): Promise<PluginResult>;
  open_source_dir(params: PluginScopedParams): Promise<OkResult>;
  import: PluginImportApi;
  runtime: PluginRuntimeApi;
}

/// 备份域 API。
export interface BackupApi {
  list(params?: BackupListParams): Promise<BackupListResult>;
  restore(params: BackupRestoreParams): Promise<BackupRestoreResult>;
  cleanup(params: BackupCleanupParams): Promise<BackupCleanupResult>;
}

/// 分屏预设域 API。
export interface PresetApi {
  list(params: WorkspaceIdParams): Promise<PresetListResult>;
  detail(params: PresetTargetParams): Promise<PresetResult>;
  set(params: PresetSetParams): Promise<PresetResult>;
  delete(params: PresetTargetParams): Promise<RemovedResult>;
  open(params: PresetTargetParams): Promise<PresetResult>;
  reopen_slot(params: PresetSlotParams): Promise<OkResult>;
}

/// 程序坞域 API。
export interface DockApi {
  get(params: WorkspaceIdParams): Promise<DockResult>;
  set(params: DockSetParams): Promise<DockResult>;
}

/// 授权域 API。
export interface PermissionApi {
  list(params: WorkspaceIdParams): Promise<PermissionListResult>;
  detail(params: PluginScopedParams): Promise<PermissionRecordResult>;
  set(params: PermissionUpdateParams): Promise<PermissionRecordResult>;
  list_dirs(params: PermissionListDirsParams): Promise<PermissionDirsResult>;
}

/// 回收站域 API。
export interface TrashApi {
  list(params: WorkspaceIdParams): Promise<TrashListView>;
  soft_delete(params: TrashSoftDeleteParams): Promise<TrashEntryResult>;
  restore(params: TrashEntryParams): Promise<TrashEntryResult>;
  purge(params: TrashEntryParams): Promise<RemovedResult>;
  empty(params: WorkspaceIdParams): Promise<TrashEmptyResult>;
}

/// 日志域 API。
export interface LogApi {
  list(params?: LogListParams): Promise<LogQueryResult>;
  export(params?: LogExportParams): Promise<LogExportResult>;
  cleanup(params?: LogCleanupParams): Promise<LogCleanupResult>;
}

/// 缓存域 API。
export interface CacheApi {
  list(): Promise<CacheListView>;
  clean(params: CacheCleanParams): Promise<CacheCleanResult>;
}

/// 全局设置域 API。
export interface SettingsApi {
  get(): Promise<SettingsResult>;
  set(params: SettingsSetParams): Promise<SettingsResult>;
}

/// 系统接入子域 API。
export interface SystemAutostartApi {
  get(): Promise<AutostartResult>;
  set(params: SystemAutostartSetParams): Promise<AutostartResult>;
}

/// 系统接入域 API。
export interface SystemApi {
  autostart: SystemAutostartApi;
}

/// 挂载源子域 API。
export interface SourceMountApi {
  list(): Promise<MountSourceListResult>;
  register(params: SourceMountRegisterParams): Promise<MountSourceResult>;
  rescan(params: SourceMountIdParams): Promise<MountSourceResult>;
  remove(params: SourceMountIdParams): Promise<RemovedResult>;
}

/// 挂载源域 API。
export interface SourceApi {
  mount: SourceMountApi;
}

/// 宿主界面语言子域 API：启动初始化后 get 总是返回具体语言代码。
export interface UiLanguageApi {
  get(): Promise<LanguageResult>;
  set(params: UiLanguageSetParams): Promise<LanguageResult>;
}

/// 宿主开发者工具子域 API。
export interface UiDevtoolsApi {
  open(params: UiDevtoolsOpenParams): Promise<OkResult>;
}

/// 宿主界面域 API。
export interface UiApi {
  language: UiLanguageApi;
  devtools: UiDevtoolsApi;
  list(): Promise<UiListResult>;
  detail(params: UiDetailParams): Promise<UiDetailView>;
  set(params: UiSetParams): Promise<OkResult>;
}

/// 主题时间表子域 API。
export interface ThemeScheduleApi {
  get(params?: ThemeScheduleGetParams): Promise<ThemeScheduleResult>;
  set(params: ThemeScheduleSetParams): Promise<ThemeScheduleResult>;
}

/// 主题域 API。
export interface ThemeApi {
  list(params?: ThemeListParams): Promise<ThemeListResult>;
  detail(params: ThemeDetailParams): Promise<ThemeDetailView>;
  set(params: ThemeSetParams): Promise<OkResult>;
  schedule: ThemeScheduleApi;
  clone(params: ThemeCloneParams): Promise<ThemeResult>;
  delete(params: ThemeDeleteParams): Promise<OkResult>;
}

/// 对话框与弹窗回调域 API。
export interface DialogApi {
  pick_directory(params?: DialogPickDirectoryParams): Promise<DialogPickDirectoryResult>;
  pick_files(params?: DialogPickFilesParams): Promise<DialogPickFilesResult>;
  native_alert(params: DialogNativeAlertParams): Promise<OkResult>;
  notify_ack(params: NotifyAckParams): Promise<OkResult>;
  confirm_respond(params: DialogConfirmRespondParams): Promise<ResolvedResult>;
  fault_resolve(params: DialogFaultResolveParams): Promise<ResolvedResult>;
  auth_dismiss(): Promise<OkResult>;
  permission_open_center(params: DialogPermissionOpenCenterParams): Promise<OkResult>;
}

/// 宿主 API 根对象：按资源分命名空间，方法名与 HOST_METHODS 完全一致。
export interface HostApi {
  file: FileApi;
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
  /// 注册宿主推送处理器，返回取消订阅函数。
  onPush(handler: HostPushHandler): () => void;
}
