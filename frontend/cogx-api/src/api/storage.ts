// 插件数据存储 API：把 Web 语义的字符串/对象/ArrayBuffer 映射到 wire 协议。

import { createApiError } from "@src/api/error";
import type { WsTransport } from "@src/transport/ws";

export interface StorageEntry {
  path: string;
  isDirectory: boolean;
  size: number | null;
  modified: number | null;
}

export interface StorageUsage {
  used: number;
  quota: number;
}

export interface StorageReadTextOptions {
  path: string;
  responseType?: "text";
}

export interface StorageReadBinaryOptions {
  path: string;
  responseType: "binary";
}

export interface StorageWriteOptions {
  path: string;
  content: unknown;
}

export interface StorageListOptions {
  path: string;
}

export interface StorageDeleteOptions {
  path: string;
}

export interface StorageApi {
  read(options: StorageReadTextOptions): Promise<{ content: string }>;
  read(options: StorageReadBinaryOptions): Promise<{ content: ArrayBuffer }>;
  write(options: StorageWriteOptions): Promise<{ ok: true }>;
  list(options: StorageListOptions): Promise<{ entries: StorageEntry[]; truncated: boolean }>;
  delete(options: StorageDeleteOptions): Promise<{ ok: true }>;
  usage(): Promise<StorageUsage>;
}

interface WireStorageEntry {
  path: string;
  is_directory: boolean;
  size: number | null;
  modified: number | null;
}

function requirePath(path: unknown): string {
  if (typeof path !== "string") {
    throw createApiError("INVALID_ARGUMENT", "path must be a string", null);
  }
  return path;
}

// 非字符串内容按 JSON 序列化为字符串；undefined 与不可序列化值按参数错误拒绝。
export function serializeStorageContent(content: unknown): string | null {
  if (typeof content === "string") {
    return content;
  }
  if (content === undefined) {
    return null;
  }
  try {
    const text = JSON.stringify(content);
    return typeof text === "string" ? text : null;
  } catch {
    return null;
  }
}

export function createStorageApi(transport: WsTransport): StorageApi {
  async function read(
    options: StorageReadTextOptions | StorageReadBinaryOptions,
  ): Promise<{ content: string } | { content: ArrayBuffer }> {
    const path = requirePath(options.path);
    if (options.responseType === "binary") {
      const response = await transport.requestWithPayload<{ byte_length: number }>(
        "storage.read",
        { path, response_type: "binary" },
      );
      if (response.payload === null) {
        throw createApiError("INTERNAL", "binary payload missing in response", null);
      }
      return { content: response.payload };
    }
    const result = await transport.request<{ content: string }>("storage.read", { path });
    return { content: result.content };
  }

  async function write(options: StorageWriteOptions): Promise<{ ok: true }> {
    const path = requirePath(options.path);
    if (options.content instanceof ArrayBuffer) {
      const result = await transport.requestBinary<{ ok: boolean }>(
        "storage.write",
        { path, content_type: "binary" },
        options.content,
      );
      if (result.ok !== true) {
        throw createApiError("INTERNAL", "unexpected storage.write result", null);
      }
      return { ok: true };
    }
    const serialized = serializeStorageContent(options.content);
    if (serialized === null) {
      throw createApiError("INVALID_ARGUMENT", "storage content is not serializable", null);
    }
    const result = await transport.request<{ ok: boolean }>("storage.write", {
      path,
      content: serialized,
    });
    if (result.ok !== true) {
      throw createApiError("INTERNAL", "unexpected storage.write result", null);
    }
    return { ok: true };
  }

  async function list(options: StorageListOptions): Promise<{
    entries: StorageEntry[];
    truncated: boolean;
  }> {
    const path = requirePath(options.path);
    const result = await transport.request<{
      entries: WireStorageEntry[];
      truncated: boolean;
    }>("storage.list", { path });
    const entries: StorageEntry[] = [];
    for (const entry of result.entries) {
      entries.push({
        path: entry.path,
        isDirectory: entry.is_directory,
        size: entry.size,
        modified: entry.modified,
      });
    }
    return { entries, truncated: result.truncated };
  }

  async function remove(options: StorageDeleteOptions): Promise<{ ok: true }> {
    const path = requirePath(options.path);
    const result = await transport.request<{ ok: boolean }>("storage.delete", { path });
    if (result.ok !== true) {
      throw createApiError("INTERNAL", "unexpected storage.delete result", null);
    }
    return { ok: true };
  }

  async function usage(): Promise<StorageUsage> {
    const result = await transport.request<{ used: number; quota: number }>(
      "storage.usage",
      {},
    );
    return { used: result.used, quota: result.quota };
  }

  return {
    read: read as StorageApi["read"],
    write,
    list,
    delete: remove,
    usage,
  };
}
