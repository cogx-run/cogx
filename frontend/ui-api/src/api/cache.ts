// 缓存域宿主 API：导入缓存列表与清理。

import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { CacheApi } from "@cogx/ui-api/host-types";
import type { CacheCleanResult } from "@cogx/ui-api/host-wire";

// 创建缓存域客户端：方法名与 wire 的 cache.* 一一对应。
export function createCacheApi(transport: HostTransport): CacheApi {
  return {
    async list(): Promise<CacheListView> {
      return transport.request<CacheListView>("cache.list", {});
    },

    async clean(stagingIds: string[], clearAll = false): Promise<CacheCleanResult> {
      return transport.request<CacheCleanResult>("cache.clean", {
        staging_ids: stagingIds,
        clear_all: clearAll,
      });
    },
  };
}
