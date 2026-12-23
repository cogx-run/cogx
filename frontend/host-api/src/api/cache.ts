// 缓存域宿主 API：导入缓存报告与清理。

import type { CacheReportView } from "@cogx/shared/types/CacheReportView";
import type { HostTransport } from "@cogx/host-api/transport";
import type { CacheApi } from "@cogx/host-api/host-types";
import type { CacheCleanResult, CacheReportResult } from "@cogx/host-api/host-wire";

// 创建缓存域客户端：方法名与 wire 的 cache.* 一一对应。
export function createCacheApi(transport: HostTransport): CacheApi {
  return {
    async list(): Promise<CacheReportView> {
      const result = await transport.request<CacheReportResult>("cache.list", {});
      return result.report;
    },

    async clean(stagingIds: string[], clearAll = false): Promise<CacheCleanResult> {
      return transport.request<CacheCleanResult>("cache.clean", {
        staging_ids: stagingIds,
        clear_all: clearAll,
      });
    },
  };
}
