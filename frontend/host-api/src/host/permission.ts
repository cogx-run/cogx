// 授权查询与合并更新：网络主机、工作区目录、存储配额与控制中心定位。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostTransport } from "@host-api/transport";
import type {
  PermissionDirsResult,
  PermissionInfo,
  PermissionRecordResult,
  PermissionUpdatePatch,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createPermissionHostApi(transport: HostTransport) {
  async function permissionGet(workspaceId: string, pluginId: string): Promise<PermissionInfo> {
    const result = await transport.request<PermissionInfo>("permission.get", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return { record: result.record, declared: result.declared ?? null };
  }

  async function permissionListDirs(workspaceId: string, path: string): Promise<string[]> {
    const result = await transport.request<PermissionDirsResult>("permission.list_dirs", {
      workspace_id: workspaceId,
      path,
    });
    return result.dirs;
  }

  async function permissionUpdate(
    workspaceId: string,
    pluginId: string,
    patch: PermissionUpdatePatch,
  ): Promise<AuthRecord> {
    const params: { [key: string]: JsonValue } = {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    };
    if (patch.network !== undefined) {
      params["network"] = { host: patch.network.host, allowed: patch.network.allowed };
    }
    if (patch.workspace !== undefined) {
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
  }

  async function permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void> {
    await transport.request("permission.open_center", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
  }

  return {
    permissionGet,
    permissionListDirs,
    permissionUpdate,
    permissionOpenCenter,
  };
}
