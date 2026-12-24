// 工作区域宿主 API：列表、详情、登记、合并更新、打开、关闭、排序、移动与外部打开。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { WorkspaceApi, WorkspaceUpdatePatch } from "@cogx/ui-api/host-types";
import type { WorkspaceListResult, WorkspaceResult } from "@cogx/ui-api/host-wire";

// 创建工作区域客户端：方法名与 wire 的 workspace.* 一一对应。
export function createWorkspaceApi(transport: HostTransport): WorkspaceApi {
  return {
    async list(): Promise<WorkspaceView[]> {
      const result = await transport.request<WorkspaceListResult>("workspace.list", {});
      return result.workspaces;
    },

    async detail(workspaceId: string): Promise<WorkspaceView> {
      const result = await transport.request<WorkspaceResult>("workspace.detail", {
        workspace_id: workspaceId,
      });
      return result.workspace;
    },

    async create(path: string, name?: string, openOnStartup = false): Promise<WorkspaceView> {
      const params: { [key: string]: JsonValue } = {
        path,
        open_on_startup: openOnStartup,
      };
      if (name !== undefined) {
        params["name"] = name;
      }
      const result = await transport.request<WorkspaceResult>("workspace.create", params);
      return result.workspace;
    },

    async set(workspaceId: string, patch: WorkspaceUpdatePatch): Promise<WorkspaceView> {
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
      const result = await transport.request<WorkspaceResult>("workspace.set", params);
      return result.workspace;
    },

    async open(workspaceId: string): Promise<WorkspaceView> {
      const result = await transport.request<WorkspaceResult>("workspace.open", {
        workspace_id: workspaceId,
      });
      return result.workspace;
    },

    async close(workspaceId: string): Promise<WorkspaceView> {
      const result = await transport.request<WorkspaceResult>("workspace.close", {
        workspace_id: workspaceId,
      });
      return result.workspace;
    },

    async delete(workspaceId: string): Promise<void> {
      await transport.request("workspace.delete", { workspace_id: workspaceId });
    },

    async move(workspaceId: string, path: string): Promise<WorkspaceView> {
      const result = await transport.request<WorkspaceResult>("workspace.move", {
        workspace_id: workspaceId,
        path,
      });
      return result.workspace;
    },

    async relocate(workspaceId: string, path: string): Promise<WorkspaceView> {
      const result = await transport.request<WorkspaceResult>("workspace.relocate", {
        workspace_id: workspaceId,
        path,
      });
      return result.workspace;
    },

    async reorder(workspaceIds: string[]): Promise<WorkspaceView[]> {
      const result = await transport.request<WorkspaceListResult>("workspace.reorder", {
        workspace_ids: workspaceIds,
      });
      return result.workspaces;
    },

    async openDir(workspaceId: string): Promise<void> {
      await transport.request("workspace.open_dir", { workspace_id: workspaceId });
    },

    async openEditor(workspaceId: string): Promise<void> {
      await transport.request("workspace.open_editor", { workspace_id: workspaceId });
    },
  };
}
