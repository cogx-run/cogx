// 缓存域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { CacheCleanParams } from "@cogx/shared/types/CacheCleanParams";
import type { CacheCleanResult } from "@cogx/shared/types/CacheCleanResult";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { CacheApi } from "../host-types";
import type { HostTransport } from "../transport";

// 创建缓存域客户端：每个方法直接转发同名 wire 方法。
export function createCacheApi(transport: HostTransport): CacheApi {
  return {
    list: () => transport.request<CacheListView>("cache.list", {}),
    clean: (params: CacheCleanParams) => transport.request<CacheCleanResult>("cache.clean", params),
  };
}
