// 授权域宿主 API：读取授权记录、按目录浏览与合并更新。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/host-api/transport";
import type { PermissionApi, PermissionUpdatePatch } from "@cogx/host-api/host-types";
import type {
  PermissionDirsResult,
  PermissionInfo,
  PermissionRecordResult,
} from "@cogx/host-api/host-wire";

// 创建授权域客户端：方法名与 wire 的 permission.* 一一对应。
export function createPermissionApi(transport: HostTransport): PermissionApi {
  return {
    async get(workspaceId: string, pluginId: string): Promise<PermissionInfo> {
      const result = await transport.request<PermissionInfo>("permission.get", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return { record: result.record, declared: result.declared ?? null };
    },

    async listDirs(workspaceId: string, path: string): Promise<string[]> {
      const result = await transport.request<PermissionDirsResult>("permission.list_dirs", {
        workspace_id: workspaceId,
        path,
      });
      return result.dirs;
    },

    async update(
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
      if (patch.quota_mb !== undefined) {
        params["quota_mb"] = patch.quota_mb;
      }
      const result = await transport.request<PermissionRecordResult>("permission.update", params);
      return result.record;
    },
  };
}
