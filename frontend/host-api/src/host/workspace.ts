// 工作区管理：登记、打开、关闭、排序、移动、偏好与数据清理。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { HostTransport } from "@host-api/transport";
import type {
  FreedBytesResult,
  ResidualReportResult,
  WorkspaceDataReportResult,
  WorkspaceListResult,
  WorkspacePreferencesPatch,
  WorkspaceResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createWorkspaceHostApi(transport: HostTransport) {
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

  return {
    listWorkspaces,
    registerWorkspace,
    openWorkspace,
    closeWorkspace,
    renameWorkspace,
    unregisterWorkspace,
    moveWorkspace,
    relocateWorkspace,
    reorderWorkspaces,
    openWorkspaceDir,
    updateWorkspacePreferences,
    openWorkspaceEditor,
    setWorkspaceOpenOnStartup,
    getWorkspaceDataReport,
    listResiduals,
    resetPluginConfig,
    deletePluginStorage,
    clearPluginAuth,
    cleanupResiduals,
  };
}
