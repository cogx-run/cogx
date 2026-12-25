// 程序坞域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { DockResult } from "@cogx/shared/types/DockResult";
import type { DockSetParams } from "@cogx/shared/types/DockSetParams";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { HostTransport } from "../transport";

/// 程序坞域 API。
export interface DockApi {
  get(params: WorkspaceIdParams): Promise<DockResult>;
  set(params: DockSetParams): Promise<DockResult>;
}

// 创建程序坞域客户端：每个方法直接转发同名 wire 方法。
export function createDockApi(transport: HostTransport): DockApi {
  return {
    get: (params: WorkspaceIdParams) => transport.request<DockResult>("dock.get", params),
    set: (params: DockSetParams) => transport.request<DockResult>("dock.set", params),
  };
}
