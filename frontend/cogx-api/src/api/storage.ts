// 插件数据存储 API：复用文件 API 公共实现，额外提供 usage 查询。

import type {
  FileApi,
  FileDeleteOptions,
  FileEntry,
  FileListOptions,
  FileReadBinaryOptions,
  FileReadTextOptions,
  FileWriteOptions,
} from "@src/api/files";
import { createFileApi, serializeFileContent } from "@src/api/files";
import type { WsTransport } from "@src/transport/ws";

export type StorageEntry = FileEntry;
export type StorageReadTextOptions = FileReadTextOptions;
export type StorageReadBinaryOptions = FileReadBinaryOptions;
export type StorageWriteOptions = FileWriteOptions;
export type StorageListOptions = FileListOptions;
export type StorageDeleteOptions = FileDeleteOptions;

export interface StorageUsage {
  used: number;
  quota: number;
}

export interface StorageApi extends FileApi {
  usage(): Promise<StorageUsage>;
}

// 保留原有导出名，内部委托给公共序列化函数。
export function serializeStorageContent(content: unknown): string | null {
  return serializeFileContent(content);
}

export function createStorageApi(transport: WsTransport): StorageApi {
  const base = createFileApi(transport, "storage");

  async function usage(): Promise<StorageUsage> {
    const result = await transport.request<{ used: number; quota: number }>("storage.usage", {});
    return { used: result.used, quota: result.quota };
  }

  return {
    read: base.read as StorageApi["read"],
    write: base.write,
    list: base.list,
    delete: base.delete,
    usage,
  };
}
