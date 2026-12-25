// 授权域宿主 API：列表、读取授权记录、按目录浏览与合并更新。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PermissionRecordView } from "@cogx/shared/types/PermissionRecordView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { PermissionApi, PermissionUpdatePatch } from "@cogx/ui-api/host-types";
import type {
  PermissionDetailResult,
  PermissionDirsResult,
  PermissionListResult,
} from "@cogx/ui-api/host-wire";

// 创建授权域客户端：方法名与 wire 的 permission.* 一一对应。
export function createPermissionApi(transport: HostTransport): PermissionApi {
  return {
    async list(workspaceId: string): Promise<PermissionRecordView[]> {
      const result = await transport.request<PermissionListResult>("permission.list", {
        workspace_id: workspaceId,
      });
      return result.records;
    },

    async detail(workspaceId: string, pluginId: string): Promise<AuthRecord> {
      const result = await transport.request<PermissionDetailResult>("permission.detail", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return result.record;
    },

    async listDirs(workspaceId: string, path: string): Promise<string[]> {
      const result = await transport.request<PermissionDirsResult>("permission.list_dirs", {
        workspace_id: workspaceId,
        path,
      });
      return result.dirs;
    },

    async set(
      workspaceId: string,
      pluginId: string,
      patch: PermissionUpdatePatch,
    ): Promise<AuthRecord> {
      const params: { [key: string]: JsonValue } = {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      };
      if (patch.network !== undefined && patch.network !== null) {
        params["network"] = { host: patch.network.host, allowed: patch.network.allowed };
      }
      if (patch.workspace !== undefined && patch.workspace !== null) {
        params["workspace"] = {
          access: patch.workspace.access,
          path: patch.workspace.path,
          allowed: patch.workspace.allowed,
        };
      }
      if (patch.csp !== undefined && patch.csp !== null) {
        params["csp"] = { static: patch.csp.static };
      }
      if (patch.quota_mb !== undefined) {
        params["quota_mb"] = patch.quota_mb;
      }
      const result = await transport.request<PermissionDetailResult>("permission.set", params);
      return result.record;
    },
  };
}
