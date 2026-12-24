// 回收站域宿主 API：列表、软删除、恢复、彻底删除与清空。

import type { TrashEntryView } from "@cogx/shared/types/TrashEntryView";
import type { TrashListView } from "@cogx/shared/types/TrashListView";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { TrashApi } from "@cogx/ui-api/host-types";
import type { TrashEmptyResult, TrashEntryResult, TrashPurgeResult } from "@cogx/ui-api/host-wire";

// 创建回收站域客户端：方法名与 wire 的 trash.* 一一对应。
export function createTrashApi(transport: HostTransport): TrashApi {
  return {
    async list(workspaceId: string): Promise<TrashListView> {
      return transport.request<TrashListView>("trash.list", {
        workspace_id: workspaceId,
      });
    },

    async softDelete(workspaceId: string, path: string): Promise<TrashEntryView> {
      const result = await transport.request<TrashEntryResult>("trash.soft_delete", {
        workspace_id: workspaceId,
        path,
      });
      return result.entry;
    },

    async restore(workspaceId: string, trashName: string): Promise<TrashEntryView> {
      const result = await transport.request<TrashEntryResult>("trash.restore", {
        workspace_id: workspaceId,
        trash_name: trashName,
      });
      return result.entry;
    },

    async purge(workspaceId: string, trashName: string): Promise<boolean> {
      const result = await transport.request<TrashPurgeResult>("trash.purge", {
        workspace_id: workspaceId,
        trash_name: trashName,
      });
      return result.removed;
    },

    async empty(workspaceId: string): Promise<number> {
      const result = await transport.request<TrashEmptyResult>("trash.empty", {
        workspace_id: workspaceId,
      });
      return result.removed;
    },
  };
}
