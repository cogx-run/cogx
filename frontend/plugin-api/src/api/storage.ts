// 插件数据存储 API：复用文件 API 公共实现，额外提供 usage 查询。

import { createFileApi } from "@src/api/files";
import type { StorageApi, StorageUsage } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { StorageApi, StorageUsage };

// 创建插件存储 API：复用通用文件读写，并补充用量查询。
export function createStorageApi(transport: PluginTransport): StorageApi {
  const base = createFileApi(transport, "storage");

  async function usage(): Promise<StorageUsage> {
    const result = await transport.request<{ used: number; quota: number }>("storage.usage", {});
    return { used: result.used, quota: result.quota };
  }

  return { ...base, usage };
}
