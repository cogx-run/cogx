// 宿主 API 客户端：强类型封装工作区、插件、导入与回收站方法，wire 字段保持 snake_case。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { CacheReportView } from "@shared/types/CacheReportView";
import type { DockConfig } from "@shared/types/DockConfig";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { LogCleanupResult } from "@shared/types/LogCleanupResult";
import type { LogExportResult } from "@shared/types/LogExportResult";
import type { LogQueryResult } from "@shared/types/LogQueryResult";
import type { MountSourceView } from "@shared/types/MountSourceView";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginReadme } from "@shared/types/PluginReadme";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetInput } from "@shared/types/PresetInput";
import type { PresetView } from "@shared/types/PresetView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { UiLabels } from "@shared/types/UiLabels";
import type { UiLanguage } from "@shared/types/UiLanguage";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostTransport } from "@src/api/transport";
import type {
  AutostartResult,
  CacheCleanResult,
  CacheReportResult,
  ConfirmRespondResult,
  DockResult,
  FaultResolveResult,
  FreedBytesResult,
  HostApi,
  HostPushEvent,
  HostPushHandler,
  ImportClipboardResult,
  ImportStagingResult,
  LanguageResult,
  LogCleanupParams,
  LogFilterParams,
  LogQueryParams,
  MountSourceListResult,
  MountSourceRemoveResult,
  MountSourceResult,
  PermissionDirsResult,
  PermissionInfo,
  PermissionRecordResult,
  PickDirectoryResult,
  PluginConfigInfo,
  PluginConfigResult,
  PluginConfigSaveResult,
  PluginDeleteResult,
  PluginListResult,
  PluginReadmeResult,
  PluginResult,
  PrepareStagingResult,
  PresetDeleteResult,
  PresetListResult,
  PresetResult,
  ProxyResult,
  ResidualReportResult,
  RunningPluginListResult,
  RunningPluginResult,
  SettingsPatch,
  SettingsResult,
  SiteDataClearResult,
  TrashEmptyResult,
  TrashEntryResult,
  TrashListResult,
  TrashPurgeResult,
  WindowAppearancePatch,
  WorkspaceDataReportResult,
  WorkspaceListResult,
  WorkspacePreferencesPatch,
  WorkspaceResult,
} from "@src/api/host-types";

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

  async function renameWorkspace(workspaceId: string, name: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.rename", {
      workspace_id: workspaceId,
      name,
    });
    return result.workspace;
  }

  async function unregisterWorkspace(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.unregister", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function moveWorkspace(workspaceId: string, path: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.move", {
      workspace_id: workspaceId,
      path,
    });
    return result.workspace;
  }

  async function relocateWorkspace(workspaceId: string, path: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.relocate", {
      workspace_id: workspaceId,
      path,
    });
    return result.workspace;
  }

  async function reorderWorkspaces(workspaceIds: string[]): Promise<WorkspaceView[]> {
    const result = await transport.request<WorkspaceListResult>("workspace.reorder", {
      workspace_ids: workspaceIds,
    });
    return result.workspaces;
  }

  async function openWorkspaceDir(workspaceId: string): Promise<void> {
    await transport.request("workspace.open_dir", { workspace_id: workspaceId });
  }

  async function updateWorkspacePreferences(
    workspaceId: string,
    patch: WorkspacePreferencesPatch,
  ): Promise<WorkspaceView> {
    const params: { [key: string]: JsonValue } = { workspace_id: workspaceId };
    if (patch.clear_auth_on_update !== undefined) {
      params["clear_auth_on_update"] = patch.clear_auth_on_update;
    }
    if (patch.external_editor !== undefined) {
      params["external_editor"] = patch.external_editor;
    }
    const result = await transport.request<WorkspaceResult>("workspace.update_preferences", params);
    return result.workspace;
  }

  async function openWorkspaceEditor(workspaceId: string): Promise<void> {
    await transport.request("workspace.open_editor", { workspace_id: workspaceId });
  }

  async function getProxy(): Promise<string | null> {
    const result = await transport.request<ProxyResult>("system.proxy_get", {});
    return result.proxy;
  }

  async function setProxy(proxy: string | null): Promise<string | null> {
    const result = await transport.request<ProxyResult>("system.proxy_set", { proxy });
    return result.proxy;
  }

  async function getAutostart(): Promise<boolean> {
    const result = await transport.request<AutostartResult>("system.autostart_get", {});
    return result.enabled;
  }

  async function setAutostart(enabled: boolean): Promise<boolean> {
    const result = await transport.request<AutostartResult>("system.autostart_set", {
      enabled,
    });
    return result.enabled;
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

  async function setPluginNavbar(
    workspaceId: string,
    pluginId: string,
    navbar: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_navbar", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      navbar,
    });
    return result.plugin;
  }

  async function setPluginOpenWithWorkspace(
    workspaceId: string,
    pluginId: string,
    openWithWorkspace: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_open_with_workspace", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      open_with_workspace: openWithWorkspace,
    });
    return result.plugin;
  }

  async function setPluginDefaultMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode | null,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_default_mode", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      mode,
    });
    return result.plugin;
  }

  async function getPluginConfig(workspaceId: string, pluginId: string): Promise<PluginConfigInfo> {
    const result = await transport.request<PluginConfigResult>("plugin.get_config", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return { config: result.config, schema: result.schema };
  }

  async function setPluginConfig(
    workspaceId: string,
    pluginId: string,
    config: PluginConfig,
  ): Promise<PluginConfig> {
    const result = await transport.request<PluginConfigSaveResult>("plugin.set_config", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      config,
    });
    return result.config;
  }

  async function getPluginReadme(
    workspaceId: string,
    pluginId: string,
  ): Promise<PluginReadme | null> {
    const result = await transport.request<PluginReadmeResult>("plugin.get_readme", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.readme;
  }

  async function deletePlugin(workspaceId: string, pluginId: string): Promise<boolean> {
    const result = await transport.request<PluginDeleteResult>("plugin.delete", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.removed;
  }

  async function openPluginSourceDir(workspaceId: string, pluginId: string): Promise<void> {
    await transport.request("plugin.open_source_dir", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
  }

  async function clearPluginSiteData(workspaceId: string, pluginId: string): Promise<boolean> {
    const result = await transport.request<SiteDataClearResult>("plugin.clear_site_data", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.cleared;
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

  async function clonePlugin(
    workspaceId: string,
    pluginId: string,
    copyData = false,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.clone", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      copy_data: copyData,
    });
    return result.plugin;
  }

  async function listRunningPlugins(workspaceId: string): Promise<RunningPluginView[]> {
    const result = await transport.request<RunningPluginListResult>("plugin.running_list", {
      workspace_id: workspaceId,
    });
    return result.plugins;
  }

  async function setWindowAppearance(
    workspaceId: string,
    pluginId: string,
    patch: WindowAppearancePatch,
  ): Promise<RunningPluginView> {
    const params: { [key: string]: JsonValue } = {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    };
    if (patch.always_on_top !== undefined) {
      params["always_on_top"] = patch.always_on_top;
    }
    if (patch.click_through !== undefined) {
      params["click_through"] = patch.click_through;
    }
    if (patch.frame !== undefined) {
      params["frame"] = patch.frame;
    }
    if (patch.opacity !== undefined) {
      params["opacity"] = patch.opacity;
    }
    if (patch.background_color !== undefined) {
      params["background_color"] = patch.background_color;
    }
    const result = await transport.request<RunningPluginResult>(
      "plugin.set_window_appearance",
      params,
    );
    return result.plugin;
  }

  async function switchPluginMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.switch_mode", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      mode,
    });
    return result.plugin;
  }

  async function centerPluginWindow(
    workspaceId: string,
    pluginId: string,
  ): Promise<RunningPluginView> {
    const result = await transport.request<RunningPluginResult>("plugin.center_window", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function setWindowDevtools(
    workspaceId: string,
    pluginId: string,
    open: boolean,
  ): Promise<RunningPluginView> {
    const result = await transport.request<RunningPluginResult>("plugin.set_window_devtools", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      open,
    });
    return result.plugin;
  }

  async function listPresets(workspaceId: string): Promise<PresetView[]> {
    const result = await transport.request<PresetListResult>("preset.list", {
      workspace_id: workspaceId,
    });
    return result.presets;
  }

  async function savePreset(workspaceId: string, preset: PresetInput): Promise<PresetView> {
    const result = await transport.request<PresetResult>("preset.save", {
      workspace_id: workspaceId,
      preset,
    });
    return result.preset;
  }

  async function deletePreset(workspaceId: string, presetId: string): Promise<boolean> {
    const result = await transport.request<PresetDeleteResult>("preset.delete", {
      workspace_id: workspaceId,
      preset_id: presetId,
    });
    return result.removed;
  }

  async function openPreset(workspaceId: string, presetId: string): Promise<PresetView> {
    const result = await transport.request<PresetResult>("preset.open", {
      workspace_id: workspaceId,
      preset_id: presetId,
    });
    return result.preset;
  }

  async function reopenPresetSlot(
    workspaceId: string,
    presetId: string,
    pluginId: string,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("preset.reopen_slot", {
      workspace_id: workspaceId,
      preset_id: presetId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function getDock(workspaceId: string): Promise<DockConfig> {
    const result = await transport.request<DockResult>("dock.get", {
      workspace_id: workspaceId,
    });
    return result.dock;
  }

  async function saveDock(workspaceId: string, dock: DockConfig): Promise<DockConfig> {
    const result = await transport.request<DockResult>("dock.save", {
      workspace_id: workspaceId,
      dock,
    });
    return result.dock;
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
    if (patch.exit_mode !== undefined) {
      request["exit_mode"] = patch.exit_mode;
    }
    const result = await transport.request<SettingsResult>("settings.set", request);
    return result.settings;
  }

  async function getLanguage(): Promise<UiLanguage | null> {
    const result = await transport.request<LanguageResult>("language.get", {});
    return result.language;
  }

  async function setLanguage(language: UiLanguage): Promise<UiLanguage> {
    const result = await transport.request<{ language: UiLanguage }>("language.set", {
      language,
    });
    return result.language;
  }

  async function setUiLabels(labels: UiLabels): Promise<void> {
    const request: { [key: string]: JsonValue } = { ...labels };
    await transport.request("ui.set_labels", request);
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

  async function resolvePluginFault(faultId: string, action: PluginFaultAction): Promise<boolean> {
    const result = await transport.request<FaultResolveResult>("fault.resolve", {
      fault_id: faultId,
      action,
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

  const pushHandlers: HostPushHandler[] = [];
  function onPush(handler: HostPushHandler): void {
    pushHandlers.push(handler);
    transport.setPushHandler((frame) => {
      for (const item of pushHandlers) {
        item(frame.event as HostPushEvent, frame.data);
      }
    });
  }

  return {
    listWorkspaces,
    registerWorkspace,
    openWorkspace,
    closeWorkspace,
    setWorkspaceOpenOnStartup,
    renameWorkspace,
    unregisterWorkspace,
    moveWorkspace,
    relocateWorkspace,
    reorderWorkspaces,
    openWorkspaceDir,
    updateWorkspacePreferences,
    openWorkspaceEditor,
    getProxy,
    setProxy,
    getAutostart,
    setAutostart,
    listPlugins,
    setPluginFavorite,
    setPluginEnabled,
    setPluginAutoReload,
    setPluginNavbar,
    setPluginOpenWithWorkspace,
    setPluginDefaultMode,
    getPluginConfig,
    setPluginConfig,
    getPluginReadme,
    deletePlugin,
    openPluginSourceDir,
    clearPluginSiteData,
    openPlugin,
    closePlugin,
    clonePlugin,
    listRunningPlugins,
    setWindowAppearance,
    switchPluginMode,
    centerPluginWindow,
    setWindowDevtools,
    listPresets,
    savePreset,
    deletePreset,
    openPreset,
    reopenPresetSlot,
    getDock,
    saveDock,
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
    getLanguage,
    setLanguage,
    setUiLabels,
    listMountSources,
    registerMountSource,
    rescanMountSource,
    removeMountSource,
    notifyClick,
    notifyDismiss,
    confirmRespond,
    resolvePluginFault,
    openDevtools,
    pickDirectory,
    onPush,
  };
}
