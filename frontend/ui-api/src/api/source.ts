// 挂载源域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { MountSourceListResult } from "@cogx/shared/types/MountSourceListResult";
import type { MountSourceResult } from "@cogx/shared/types/MountSourceResult";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { SourceMountIdParams } from "@cogx/shared/types/SourceMountIdParams";
import type { SourceMountListParams } from "@cogx/shared/types/SourceMountListParams";
import type { SourceMountRegisterParams } from "@cogx/shared/types/SourceMountRegisterParams";
import type { SourceMountRenameParams } from "@cogx/shared/types/SourceMountRenameParams";
import type { HostTransport } from "../transport";

/// 挂载源子域 API。
export interface SourceMountApi {
  list(params?: SourceMountListParams): Promise<MountSourceListResult>;
  register(params: SourceMountRegisterParams): Promise<MountSourceResult>;
  rescan(params: SourceMountIdParams): Promise<MountSourceResult>;
  rename(params: SourceMountRenameParams): Promise<MountSourceResult>;
  open_dir(params: SourceMountIdParams): Promise<OkResult>;
  remove(params: SourceMountIdParams): Promise<RemovedResult>;
}

/// 挂载源域 API。
export interface SourceApi {
  mount: SourceMountApi;
}

// 创建挂载源域客户端：source.mount.* 子命名空间。
export function createSourceApi(transport: HostTransport): SourceApi {
  return {
    mount: {
      list: (params?: SourceMountListParams) =>
        transport.request<MountSourceListResult>("source.mount.list", params ?? {}),
      register: (params: SourceMountRegisterParams) =>
        transport.request<MountSourceResult>("source.mount.register", params),
      rescan: (params: SourceMountIdParams) =>
        transport.request<MountSourceResult>("source.mount.rescan", params),
      rename: (params: SourceMountRenameParams) =>
        transport.request<MountSourceResult>("source.mount.rename", params),
      open_dir: (params: SourceMountIdParams) =>
        transport.request<OkResult>("source.mount.open_dir", params),
      remove: (params: SourceMountIdParams) =>
        transport.request<RemovedResult>("source.mount.remove", params),
    },
  };
}
