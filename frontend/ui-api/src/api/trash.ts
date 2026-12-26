// 回收站域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { TrashEmptyResult } from "@cogx/shared/types/TrashEmptyResult";
import type { TrashEntryParams } from "@cogx/shared/types/TrashEntryParams";
import type { TrashEntryResult } from "@cogx/shared/types/TrashEntryResult";
import type { TrashListView } from "@cogx/shared/types/TrashListView";
import type { TrashListParams } from "@cogx/shared/types/TrashListParams";
import type { TrashSoftDeleteParams } from "@cogx/shared/types/TrashSoftDeleteParams";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { HostTransport } from "../transport";

/// 回收站域 API。
export interface TrashApi {
  list(params: TrashListParams): Promise<TrashListView>;
  soft_delete(params: TrashSoftDeleteParams): Promise<TrashEntryResult>;
  restore(params: TrashEntryParams): Promise<TrashEntryResult>;
  purge(params: TrashEntryParams): Promise<RemovedResult>;
  empty(params: WorkspaceIdParams): Promise<TrashEmptyResult>;
}

// 创建回收站域客户端：每个方法直接转发同名 wire 方法。
export function createTrashApi(transport: HostTransport): TrashApi {
  return {
    list: (params: TrashListParams) => transport.request<TrashListView>("trash.list", params),
    soft_delete: (params: TrashSoftDeleteParams) =>
      transport.request<TrashEntryResult>("trash.soft_delete", params),
    restore: (params: TrashEntryParams) =>
      transport.request<TrashEntryResult>("trash.restore", params),
    purge: (params: TrashEntryParams) => transport.request<RemovedResult>("trash.purge", params),
    empty: (params: WorkspaceIdParams) =>
      transport.request<TrashEmptyResult>("trash.empty", params),
  };
}
