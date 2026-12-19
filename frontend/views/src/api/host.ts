// 宿主 API 客户端：强类型封装工作区、插件、导入与回收站方法，wire 字段保持 snake_case。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { CacheReportView } from "@shared/types/CacheReportView";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { LogCleanupResult } from "@shared/types/LogCleanupResult";
import type { LogExportResult } from "@shared/types/LogExportResult";
import type { LogQueryResult } from "@shared/types/LogQueryResult";
import type { MountSourceView } from "@shared/types/MountSourceView";
import type { PluginPermissions } from "@shared/types/PluginPermissions";
import type { PluginView } from "@shared/types/PluginView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { StartupMode } from "@shared/types/StartupMode";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostTransport } from "@src/api/transport";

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
}

/// 宿主 API 方法表：全部经由 @src/api 强类型封装，禁止视图层裸写 WS 调用。
export interface HostApi {
  listWorkspaces(): Promise<WorkspaceView[]>;
  registerWorkspace(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  openWorkspace(workspaceId: string): Promise<WorkspaceView>;
  closeWorkspace(workspaceId: string): Promise<WorkspaceView>;
  setWorkspaceOpenOnStartup(workspaceId: string, openOnStartup: boolean): Promise<WorkspaceView>;
  listPlugins(workspaceId: string): Promise<PluginView[]>;
  setPluginFavorite(workspaceId: string, pluginId: string, favorited: boolean): Promise<PluginView>;
  setPluginEnabled(workspaceId: string, pluginId: string, enabled: boolean): Promise<PluginView>;
  setPluginAutoReload(
    workspaceId: string,
    pluginId: string,
    autoReload: boolean,
  ): Promise<PluginView>;
  openPlugin(workspaceId: string, pluginId: string): Promise<PluginView>;
  closePlugin(workspaceId: string, pluginId: string): Promise<PluginView>;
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
  listMountSources(): Promise<MountSourceView[]>;
  registerMountSource(path: string): Promise<MountSourceView>;
  rescanMountSource(sourceId: string): Promise<MountSourceView>;
  removeMountSource(sourceId: string): Promise<boolean>;
  notifyClick(notificationId: string): Promise<void>;
  notifyDismiss(notificationId: string): Promise<void>;
  confirmRespond(requestId: string, confirmed: boolean): Promise<boolean>;
  openDevtools(windowLabel: string): Promise<void>;
  pickDirectory(title?: string): Promise<string | null>;
  onPush(handler: (event: string, data: JsonValue) => void): void;
}

interface WorkspaceListResult {
  workspaces: WorkspaceView[];
}

interface WorkspaceResult {
  workspace: WorkspaceView;
}

interface PluginListResult {
  plugins: PluginView[];
}

interface PluginResult {
  plugin: PluginView;
}

interface ImportStagingResult {
  outcomes: ImportOutcomeView[];
}

interface ImportClipboardResult {
  outcome: ImportOutcomeView;
}

interface TrashEntryResult {
  entry: TrashEntryView;
}

interface TrashPurgeResult {
  removed: boolean;
}

interface TrashEmptyResult {
  removed: number;
}

interface PermissionRecordResult {
  record: AuthRecord;
}

interface PermissionDirsResult {
  dirs: string[];
}

interface WorkspaceDataReportResult {
  report: WorkspaceDataView;
}

interface ResidualReportResult {
  report: ResidualReportView;
}

interface FreedBytesResult {
  freed_bytes: number;
}

interface SettingsResult {
  settings: GlobalSettings;
}

interface MountSourceListResult {
  sources: MountSourceView[];
}

interface MountSourceResult {
  source: MountSourceView;
}

interface MountSourceRemoveResult {
  removed: boolean;
}

interface PickDirectoryResult {
  path: string | null;
}

interface CacheReportResult {
  report: CacheReportView;
}

interface ConfirmRespondResult {
  resolved: boolean;
}

// 把日志筛选条件转成 snake_case JSON 参数，忽略未提供的字段。
function buildLogFilterJson(params: LogFilterParams): { [key: string]: JsonValue } {
  const result: { [key: string]: JsonValue } = {};
  if (params.log_type !== undefined && params.log_type.length > 0) {
    result["log_type"] = params.log_type;
  }
  if (params.levels !== undefined && params.levels.length > 0) {
    result["levels"] = params.levels;
  }
  if (params.workspace_id !== undefined && params.workspace_id.length > 0) {
    result["workspace_id"] = params.workspace_id;
  }
  if (params.plugin_id !== undefined && params.plugin_id.length > 0) {
    result["plugin_id"] = params.plugin_id;
  }
  return result;
}

// 创建宿主 API 客户端；每个方法只做参数整形与结果解包。
export function createHostApi(transport: HostTransport): HostApi {
  async function listWorkspaces(): Promise<WorkspaceView[]> {
    const result = await transport.request<WorkspaceListResult>("workspace.list", {});
    return result.workspaces;
  }

  async function registerWorkspace(
    path: string,
    name?: string,
    openOnStartup = false,
  ): Promise<WorkspaceView> {
    const params: { [key: string]: JsonValue } = {
      path,
      open_on_startup: openOnStartup,
    };
    if (name !== undefined) {
      params["name"] = name;
    }
    const result = await transport.request<WorkspaceResult>("workspace.register", params);
    return result.workspace;
  }

  async function openWorkspace(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.open", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function closeWorkspace(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.close", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function listPlugins(workspaceId: string): Promise<PluginView[]> {
    const result = await transport.request<PluginListResult>("plugin.list", {
      workspace_id: workspaceId,
    });
    return result.plugins;
  }

  async function setPluginFavorite(
    workspaceId: string,
    pluginId: string,
    favorited: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_favorite", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      favorited,
    });
    return result.plugin;
  }

  async function setPluginEnabled(
    workspaceId: string,
    pluginId: string,
    enabled: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_enabled", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      enabled,
    });
    return result.plugin;
  }

  async function setPluginAutoReload(
    workspaceId: string,
    pluginId: string,
    autoReload: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_auto_reload", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      auto_reload: autoReload,
    });
    return result.plugin;
  }

  async function openPlugin(workspaceId: string, pluginId: string): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.open", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function closePlugin(workspaceId: string, pluginId: string): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.close", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function prepareStaging(stagingId: string): Promise<PrepareStagingResult> {
    return transport.request<PrepareStagingResult>("plugin.prepare_staging", {
      staging_id: stagingId,
    });
  }

  async function importStaging(
    workspaceId: string,
    stagingIds: string[],
  ): Promise<ImportOutcomeView[]> {
    const result = await transport.request<ImportStagingResult>("plugin.import_staging", {
      workspace_id: workspaceId,
      staging_ids: stagingIds,
    });
    return result.outcomes;
  }

  async function importClipboard(
    workspaceId: string,
    html: string,
    name?: string,
  ): Promise<ImportOutcomeView> {
    const params: { [key: string]: JsonValue } = {
      workspace_id: workspaceId,
      html,
    };
    if (name !== undefined && name.length > 0) {
      params["name"] = name;
    }
    const result = await transport.request<ImportClipboardResult>(
      "plugin.import_clipboard",
      params,
    );
    return result.outcome;
  }

  async function listTrash(workspaceId: string): Promise<TrashListResult> {
    return transport.request<TrashListResult>("trash.list", {
      workspace_id: workspaceId,
    });
  }

  async function softDeleteToTrash(workspaceId: string, path: string): Promise<TrashEntryView> {
    const result = await transport.request<TrashEntryResult>("trash.soft_delete", {
      workspace_id: workspaceId,
      path,
    });
    return result.entry;
  }

  async function restoreTrash(workspaceId: string, trashName: string): Promise<TrashEntryView> {
    const result = await transport.request<TrashEntryResult>("trash.restore", {
      workspace_id: workspaceId,
      trash_name: trashName,
    });
    return result.entry;
  }

  async function purgeTrash(workspaceId: string, trashName: string): Promise<boolean> {
    const result = await transport.request<TrashPurgeResult>("trash.purge", {
      workspace_id: workspaceId,
      trash_name: trashName,
    });
    return result.removed;
  }

  async function emptyTrash(workspaceId: string): Promise<number> {
    const result = await transport.request<TrashEmptyResult>("trash.empty", {
      workspace_id: workspaceId,
    });
    return result.removed;
  }

  async function getPermission(workspaceId: string, pluginId: string): Promise<PermissionInfo> {
    const result = await transport.request<PermissionInfo>("permission.get", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return { record: result.record, declared: result.declared ?? null };
  }

  async function setPermissionNetwork(
    workspaceId: string,
    pluginId: string,
    host: string,
    allowed: boolean,
  ): Promise<AuthRecord> {
    const result = await transport.request<PermissionRecordResult>("permission.set_network", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      host,
      allowed,
    });
    return result.record;
  }

  async function setPermissionWorkspace(
    workspaceId: string,
    pluginId: string,
    access: "read" | "write",
    path: string,
    allowed: boolean,
  ): Promise<AuthRecord> {
    const result = await transport.request<PermissionRecordResult>("permission.set_workspace", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      access,
      path,
      allowed,
    });
    return result.record;
  }

  async function setPermissionQuota(
    workspaceId: string,
    pluginId: string,
    quotaMb: number,
  ): Promise<AuthRecord> {
    const result = await transport.request<PermissionRecordResult>("permission.set_quota", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      quota_mb: quotaMb,
    });
    return result.record;
  }

  async function listWorkspaceDirectories(workspaceId: string, path: string): Promise<string[]> {
    const result = await transport.request<PermissionDirsResult>("permission.list_dirs", {
      workspace_id: workspaceId,
      path,
    });
    return result.dirs;
  }

  async function setWorkspaceOpenOnStartup(
    workspaceId: string,
    openOnStartup: boolean,
  ): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.set_open_on_startup", {
      workspace_id: workspaceId,
      open_on_startup: openOnStartup,
    });
    return result.workspace;
  }

  async function getWorkspaceDataReport(workspaceId: string): Promise<WorkspaceDataView> {
    const result = await transport.request<WorkspaceDataReportResult>("workspace.data_report", {
      workspace_id: workspaceId,
    });
    return result.report;
  }

  async function listResiduals(workspaceId: string): Promise<ResidualReportView> {
    const result = await transport.request<ResidualReportResult>("workspace.residual_list", {
      workspace_id: workspaceId,
    });
    return result.report;
  }

  async function resetPluginConfig(workspaceId: string, pluginId: string): Promise<number> {
    const result = await transport.request<FreedBytesResult>("workspace.reset_config", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.freed_bytes;
  }

  async function deletePluginStorage(workspaceId: string, pluginId: string): Promise<number> {
    const result = await transport.request<FreedBytesResult>("workspace.delete_storage", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.freed_bytes;
  }

  async function clearPluginAuth(workspaceId: string, pluginId: string): Promise<number> {
    const result = await transport.request<FreedBytesResult>("workspace.clear_auth", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.freed_bytes;
  }

  async function cleanupResiduals(
    workspaceId: string,
  ): Promise<{ freed_bytes: number; plugin_count: number }> {
    return transport.request<{ freed_bytes: number; plugin_count: number }>(
      "workspace.residual_cleanup_all",
      { workspace_id: workspaceId },
    );
  }

  async function queryLogs(params: LogQueryParams): Promise<LogQueryResult> {
    const request: { [key: string]: JsonValue } = buildLogFilterJson(params);
    if (params.offset !== undefined) {
      request["offset"] = params.offset;
    }
    if (params.limit !== undefined) {
      request["limit"] = params.limit;
    }
    return transport.request<LogQueryResult>("log.query", request);
  }

  async function exportLogs(params: LogFilterParams): Promise<LogExportResult> {
    return transport.request<LogExportResult>("log.export", buildLogFilterJson(params));
  }

  async function cleanupLogs(params: LogCleanupParams): Promise<LogCleanupResult> {
    const request: { [key: string]: JsonValue } = {};
    if (params.log_type !== undefined && params.log_type.length > 0) {
      request["log_type"] = params.log_type;
    }
    if (params.before_date !== undefined && params.before_date.length > 0) {
      request["before_date"] = params.before_date;
    }
    if (params.from_date !== undefined && params.from_date.length > 0) {
      request["from_date"] = params.from_date;
    }
    if (params.to_date !== undefined && params.to_date.length > 0) {
      request["to_date"] = params.to_date;
    }
    return transport.request<LogCleanupResult>("log.cleanup", request);
  }

  async function listCache(): Promise<CacheReportView> {
    const result = await transport.request<CacheReportResult>("cache.list", {});
    return result.report;
  }

  async function cleanCache(stagingIds: string[], clearAll = false): Promise<CacheCleanResult> {
    return transport.request<CacheCleanResult>("cache.clean", {
      staging_ids: stagingIds,
      clear_all: clearAll,
    });
  }

  async function getSettings(): Promise<GlobalSettings> {
    const result = await transport.request<SettingsResult>("settings.get", {});
    return result.settings;
  }

  async function setSettings(patch: SettingsPatch): Promise<GlobalSettings> {
    const request: { [key: string]: JsonValue } = {};
    if (patch.startup_mode !== undefined) {
      request["startup_mode"] = patch.startup_mode;
    }
    if (patch.batch_startup_enabled !== undefined) {
      request["batch_startup_enabled"] = patch.batch_startup_enabled;
    }
    const result = await transport.request<SettingsResult>("settings.set", request);
    return result.settings;
  }

  async function listMountSources(): Promise<MountSourceView[]> {
    const result = await transport.request<MountSourceListResult>("source.mount_list", {});
    return result.sources;
  }

  async function registerMountSource(path: string): Promise<MountSourceView> {
    const result = await transport.request<MountSourceResult>("source.mount_register", {
      path,
    });
    return result.source;
  }

  async function rescanMountSource(sourceId: string): Promise<MountSourceView> {
    const result = await transport.request<MountSourceResult>("source.mount_rescan", {
      source_id: sourceId,
    });
    return result.source;
  }

  async function removeMountSource(sourceId: string): Promise<boolean> {
    const result = await transport.request<MountSourceRemoveResult>("source.mount_remove", {
      source_id: sourceId,
    });
    return result.removed;
  }

  async function notifyClick(notificationId: string): Promise<void> {
    await transport.request("notify.click", { notification_id: notificationId });
  }

  async function notifyDismiss(notificationId: string): Promise<void> {
    await transport.request("notify.dismiss", { notification_id: notificationId });
  }

  async function confirmRespond(requestId: string, confirmed: boolean): Promise<boolean> {
    const result = await transport.request<ConfirmRespondResult>("confirm.respond", {
      request_id: requestId,
      confirmed,
    });
    return result.resolved;
  }

  async function openDevtools(windowLabel: string): Promise<void> {
    await transport.request("internal.open_devtools", { window_label: windowLabel });
  }

  async function pickDirectory(title?: string): Promise<string | null> {
    const params: Record<string, JsonValue> = {};
    if (title !== undefined && title.length > 0) {
      params["title"] = title;
    }
    const result = await transport.request<PickDirectoryResult>("dialog.pick_directory", params);
    return result.path;
  }

  function onPush(handler: (event: string, data: JsonValue) => void): void {
    transport.setPushHandler((frame) => {
      handler(frame.event, frame.data);
    });
  }

  return {
    listWorkspaces,
    registerWorkspace,
    openWorkspace,
    closeWorkspace,
    setWorkspaceOpenOnStartup,
    listPlugins,
    setPluginFavorite,
    setPluginEnabled,
    setPluginAutoReload,
    openPlugin,
    closePlugin,
    prepareStaging,
    importStaging,
    importClipboard,
    listTrash,
    softDeleteToTrash,
    restoreTrash,
    purgeTrash,
    emptyTrash,
    getPermission,
    setPermissionNetwork,
    setPermissionWorkspace,
    setPermissionQuota,
    listWorkspaceDirectories,
    getWorkspaceDataReport,
    listResiduals,
    resetPluginConfig,
    deletePluginStorage,
    clearPluginAuth,
    cleanupResiduals,
    queryLogs,
    exportLogs,
    cleanupLogs,
    listCache,
    cleanCache,
    getSettings,
    setSettings,
    listMountSources,
    registerMountSource,
    rescanMountSource,
    removeMountSource,
    notifyClick,
    notifyDismiss,
    confirmRespond,
    openDevtools,
    pickDirectory,
    onPush,
  };
}
