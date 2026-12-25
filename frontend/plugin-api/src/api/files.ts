// 文件类 API 公共实现：storage 与 workspace 共用同一套读写列删协议与结果形状。

import { createApiError } from "@src/api/error";
import { requireString } from "@src/api/validate";
import type {
  FileApi,
  FileDeleteOptions,
  FileEntry,
  FileListOptions,
  FileReadBinaryOptions,
  FileReadTextOptions,
  FileWriteOptions,
} from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type {
  FileApi,
  FileDeleteOptions,
  FileEntry,
  FileListOptions,
  FileReadBinaryOptions,
  FileReadTextOptions,
  FileWriteOptions,
};

/// 命名空间：`storage` 走插件数据目录，`workspace` 走工作区根目录（需授权）。
export type FileNamespace = "storage" | "workspace";

interface WireFileEntry {
  path: string;
  is_directory: boolean;
  size: number | null;
  modified: number | null;
}

// 非字符串内容按 JSON 序列化为字符串；undefined 与不可序列化值返回 null。
export function serializeFileContent(content: unknown): string | null {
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

// 校验宿主写删结果：非 ok 响应按内部协议错误处理。
function requireOk(result: { ok: boolean }, message: string): void {
  if (result.ok !== true) {
    throw createApiError("INTERNAL", message);
  }
}

// 按命名空间创建文件 API；wire 方法名为 `<namespace>.<method>`，字段 snake_case。
export function createFileApi(transport: PluginTransport, namespace: FileNamespace): FileApi {
  async function read(
    options: FileReadTextOptions | FileReadBinaryOptions,
  ): Promise<{ content: string } | { content: ArrayBuffer }> {
    const path = requireString(options?.path, "path must be a string");
    if (options.responseType === "binary") {
      const response = await transport.requestWithPayload<{ byte_length: number }>(
        `${namespace}.read`,
        {
          path,
          response_type: "binary",
        },
      );
      if (response.payload === null) {
        throw createApiError("INTERNAL", "binary payload missing in response");
      }
      return { content: response.payload };
    }
    const result = await transport.request<{ content: string }>(`${namespace}.read`, { path });
    return { content: result.content };
  }

  async function write(options: FileWriteOptions): Promise<{ ok: true }> {
    const path = requireString(options?.path, "path must be a string");
    if (options.content instanceof ArrayBuffer) {
      const result = await transport.requestBinary<{ ok: boolean }>(
        `${namespace}.write`,
        { path, content_type: "binary" },
        options.content,
      );
      requireOk(result, `unexpected ${namespace}.write result`);
      return { ok: true };
    }
    const serialized = serializeFileContent(options.content);
    if (serialized === null) {
      throw createApiError("INVALID_ARGUMENT", `${namespace} content is not serializable`);
    }
    const result = await transport.request<{ ok: boolean }>(`${namespace}.write`, {
      path,
      content: serialized,
    });
    requireOk(result, `unexpected ${namespace}.write result`);
    return { ok: true };
  }

  async function list(options: FileListOptions): Promise<{
    entries: FileEntry[];
    truncated: boolean;
  }> {
    const path = requireString(options?.path, "path must be a string");
    const result = await transport.request<{
      entries: WireFileEntry[];
      truncated: boolean;
    }>(`${namespace}.list`, { path });
    const entries: FileEntry[] = [];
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

  async function remove(options: FileDeleteOptions): Promise<{ ok: true }> {
    const path = requireString(options?.path, "path must be a string");
    const result = await transport.request<{ ok: boolean }>(`${namespace}.delete`, { path });
    requireOk(result, `unexpected ${namespace}.delete result`);
    return { ok: true };
  }

  return {
    read: read as FileApi["read"],
    write,
    list,
    delete: remove,
  };
}
