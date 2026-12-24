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
import { createFileApi } from "@src/api/files";
import type { PluginTransport } from "@src/transport/types";

export type StorageEntry = FileEntry;
export type StorageReadTextOptions = FileReadTextOptions;
export type StorageReadBinaryOptions = FileReadBinaryOptions;
export type StorageWriteOptions = FileWriteOptions;
export type StorageListOptions = FileListOptions;
export type StorageDeleteOptions = FileDeleteOptions;

/// 存储用量返回值：已用字节与当前配额字节。
export interface StorageUsage {
  used: number;
  quota: number;
}

/// 插件存储 API：在通用文件 API 之上增加免授权配额查询。
export interface StorageApi extends FileApi {
  usage(): Promise<StorageUsage>;
}

// 创建插件存储 API：复用通用文件读写，并补充用量查询。
export function createStorageApi(transport: PluginTransport): StorageApi {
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
