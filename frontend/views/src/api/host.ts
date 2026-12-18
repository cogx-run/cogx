// 宿主 API 客户端：强类型封装工作区、插件、导入与回收站方法，wire 字段保持 snake_case。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { PluginPermissions } from "@shared/types/PluginPermissions";
import type { PluginView } from "@shared/types/PluginView";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostTransport } from "@src/api/transport";

export interface PrepareStagingResult {
  staging_id: string;
  source_name: string;
  candidates: ImportCandidateView[];
}

export interface TrashListResult {
  entries: TrashEntryView[];
  size_bytes: number;
  warn_bytes: number;
}

export interface PermissionInfo {
  record: AuthRecord;
  declared: PluginPermissions | null;
}

export interface HostApi {
  listWorkspaces(): Promise<WorkspaceView[]>;
  registerWorkspace(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  openWorkspace(workspaceId: string): Promise<WorkspaceView>;
  closeWorkspace(workspaceId: string): Promise<WorkspaceView>;
  listPlugins(workspaceId: string): Promise<PluginView[]>;
  setPluginFavorite(workspaceId: string, pluginId: string, favorited: boolean): Promise<PluginView>;
  setPluginEnabled(workspaceId: string, pluginId: string, enabled: boolean): Promise<PluginView>;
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
    listPlugins,
    setPluginFavorite,
    setPluginEnabled,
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
    onPush,
  };
}
