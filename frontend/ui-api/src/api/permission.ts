// 授权域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PermissionDirsResult } from "@cogx/shared/types/PermissionDirsResult";
import type { PermissionEntriesResult } from "@cogx/shared/types/PermissionEntriesResult";
import type { PermissionListDirsParams } from "@cogx/shared/types/PermissionListDirsParams";
import type { PermissionListParams } from "@cogx/shared/types/PermissionListParams";
import type { PermissionListResult } from "@cogx/shared/types/PermissionListResult";
import type { PermissionRecordResult } from "@cogx/shared/types/PermissionRecordResult";
import type { PermissionUpdateParams } from "@cogx/shared/types/PermissionUpdateParams";
import type { PluginScopedParams } from "@cogx/shared/types/PluginScopedParams";
import type { HostTransport } from "../transport";

/// 授权域 API。
export interface PermissionApi {
  list(params: PermissionListParams): Promise<PermissionListResult>;
  detail(params: PluginScopedParams): Promise<PermissionRecordResult>;
  set(params: PermissionUpdateParams): Promise<PermissionRecordResult>;
  list_dirs(params: PermissionListDirsParams): Promise<PermissionDirsResult>;
  list_entries(params: PermissionListDirsParams): Promise<PermissionEntriesResult>;
  open_dialog(params: PluginScopedParams): Promise<OkResult>;
}

// 创建授权域客户端：每个方法直接转发同名 wire 方法。
export function createPermissionApi(transport: HostTransport): PermissionApi {
  return {
    list: (params: PermissionListParams) =>
      transport.request<PermissionListResult>("permission.list", params),
    detail: (params: PluginScopedParams) =>
      transport.request<PermissionRecordResult>("permission.detail", params),
    set: (params: PermissionUpdateParams) =>
      transport.request<PermissionRecordResult>("permission.set", params),
    list_dirs: (params: PermissionListDirsParams) =>
      transport.request<PermissionDirsResult>("permission.list_dirs", params),
    list_entries: (params: PermissionListDirsParams) =>
      transport.request<PermissionEntriesResult>("permission.list_entries", params),
    open_dialog: (params: PluginScopedParams) =>
      transport.request<OkResult>("permission.open_dialog", params),
  };
}
