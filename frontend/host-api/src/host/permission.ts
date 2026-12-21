// 授权查询与逐项授予：网络主机、工作区目录与存储配额。

import type { AuthRecord } from "@shared/types/AuthRecord";
import type { HostTransport } from "@host-api/transport";
import type {
  PermissionDirsResult,
  PermissionInfo,
  PermissionRecordResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createPermissionHostApi(transport: HostTransport) {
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

  return {
    getPermission,
    setPermissionNetwork,
    setPermissionWorkspace,
    setPermissionQuota,
    listWorkspaceDirectories,
  };
}
