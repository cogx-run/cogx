// 工作区管理：登记、合并更新、打开、关闭、排序、移动与数据清理。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { WorkspaceCleanupTarget } from "@shared/types/WorkspaceCleanupTarget";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { HostTransport } from "@host-api/transport";
import type {
  ResidualReportResult,
  WorkspaceCleanupResult,
  WorkspaceDataReportResult,
  WorkspaceListResult,
  WorkspaceResult,
  WorkspaceUpdatePatch,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createWorkspaceHostApi(transport: HostTransport) {
  async function workspaceList(): Promise<WorkspaceView[]> {
    const result = await transport.request<WorkspaceListResult>("workspace.list", {});
    return result.workspaces;
  }

  async function workspaceRegister(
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

  async function workspaceUpdate(
    workspaceId: string,
    patch: WorkspaceUpdatePatch,
  ): Promise<WorkspaceView> {
    const params: { [key: string]: JsonValue } = { workspace_id: workspaceId };
    if (patch.name !== undefined) {
      params["name"] = patch.name;
    }
    if (patch.open_on_startup !== undefined) {
      params["open_on_startup"] = patch.open_on_startup;
    }
    if (patch.clear_auth_on_update !== undefined) {
      params["clear_auth_on_update"] = patch.clear_auth_on_update;
    }
    if (patch.external_editor !== undefined) {
      params["external_editor"] = patch.external_editor;
    }
    const result = await transport.request<WorkspaceResult>("workspace.update", params);
    return result.workspace;
  }

  async function workspaceOpen(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.open", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function workspaceClose(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.close", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function workspaceUnregister(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.unregister", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function workspaceMove(workspaceId: string, path: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.move", {
      workspace_id: workspaceId,
      path,
    });
    return result.workspace;
  }

  async function workspaceRelocate(workspaceId: string, path: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.relocate", {
      workspace_id: workspaceId,
      path,
    });
    return result.workspace;
  }

  async function workspaceReorder(workspaceIds: string[]): Promise<WorkspaceView[]> {
    const result = await transport.request<WorkspaceListResult>("workspace.reorder", {
      workspace_ids: workspaceIds,
    });
    return result.workspaces;
  }

  async function workspaceOpenDir(workspaceId: string): Promise<void> {
    await transport.request("workspace.open_dir", { workspace_id: workspaceId });
  }

  async function workspaceOpenEditor(workspaceId: string): Promise<void> {
    await transport.request("workspace.open_editor", { workspace_id: workspaceId });
  }

  async function workspaceDataReport(workspaceId: string): Promise<WorkspaceDataView> {
    const result = await transport.request<WorkspaceDataReportResult>("workspace.data_report", {
      workspace_id: workspaceId,
    });
    return result.report;
  }

  async function workspaceResidualList(workspaceId: string): Promise<ResidualReportView> {
    const result = await transport.request<ResidualReportResult>("workspace.residual_list", {
      workspace_id: workspaceId,
    });
    return result.report;
  }

  async function workspaceCleanup(
    workspaceId: string,
    target: WorkspaceCleanupTarget,
    pluginId?: string,
  ): Promise<WorkspaceCleanupResult> {
    const params: { [key: string]: JsonValue } = {
      workspace_id: workspaceId,
      target,
    };
    if (pluginId !== undefined) {
      params["plugin_id"] = pluginId;
    }
    return transport.request<WorkspaceCleanupResult>("workspace.cleanup", params);
  }

  return {
    workspaceList,
    workspaceRegister,
    workspaceUpdate,
    workspaceOpen,
    workspaceClose,
    workspaceUnregister,
    workspaceMove,
    workspaceRelocate,
    workspaceReorder,
    workspaceOpenDir,
    workspaceOpenEditor,
    workspaceDataReport,
    workspaceResidualList,
    workspaceCleanup,
  };
}
