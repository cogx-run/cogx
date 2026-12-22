// 程序坞域宿主 API：读取与保存工作区程序坞配置。

import type { DockConfig } from "@shared/types/DockConfig";
import type { HostTransport } from "@host-api/transport";
import type { DockApi } from "@host-api/host-types";
import type { DockResult } from "@host-api/host-wire";

// 创建程序坞域客户端：方法名与 wire 的 dock.* 一一对应。
export function createDockApi(transport: HostTransport): DockApi {
  return {
    async get(workspaceId: string): Promise<DockConfig> {
      const result = await transport.request<DockResult>("dock.get", {
        workspace_id: workspaceId,
      });
      return result.dock;
    },

    async save(workspaceId: string, dock: DockConfig): Promise<DockConfig> {
      const result = await transport.request<DockResult>("dock.save", {
        workspace_id: workspaceId,
        dock,
      });
      return result.dock;
    },
  };
}
