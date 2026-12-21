// 回收站：列表、软删除、恢复、彻底删除与清空。

import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { HostTransport } from "@host-api/transport";
import type {
  TrashEmptyResult,
  TrashEntryResult,
  TrashListResult,
  TrashPurgeResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createTrashHostApi(transport: HostTransport) {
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

  return {
    listTrash,
    softDeleteToTrash,
    restoreTrash,
    purgeTrash,
    emptyTrash,
  };
}
