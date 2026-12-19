// 文件类 API 公共实现：storage 与 workspace 共用同一套读写列删协议与结果形状。

import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

/// 文件列表条目（JS 侧沿用 Web 风格的 camelCase 字段）。
export interface FileEntry {
  path: string;
  isDirectory: boolean;
  size: number | null;
  modified: number | null;
}

/// 文本读取入参：路径与可选的 `responseType: "text"`。
export interface FileReadTextOptions {
  path: string;
  responseType?: "text";
}

/// 二进制读取入参：`responseType: "binary"` 时返回原始载荷。
export interface FileReadBinaryOptions {
  path: string;
  responseType: "binary";
}

/// 写入入参：文本或 ArrayBuffer 内容，二进制走原始载荷。
export interface FileWriteOptions {
  path: string;
  content: unknown;
}

/// 列目录入参：空串表示根目录，只返回单层条目。
export interface FileListOptions {
  path: string;
}

/// 删除入参：待删除的相对路径；storage 硬删、workspace 软删。
export interface FileDeleteOptions {
  path: string;
}

/// 文件命名空间 API：read / write / list / delete 四个方法。
export interface FileApi {
  read(options: FileReadTextOptions): Promise<{ content: string }>;
  read(options: FileReadBinaryOptions): Promise<{ content: ArrayBuffer }>;
  write(options: FileWriteOptions): Promise<{ ok: true }>;
  list(options: FileListOptions): Promise<{ entries: FileEntry[]; truncated: boolean }>;
  delete(options: FileDeleteOptions): Promise<{ ok: true }>;
}

/// 命名空间：`storage` 走插件数据目录，`workspace` 走工作区根目录（需授权）。
export type FileNamespace = "storage" | "workspace";

interface WireFileEntry {
  path: string;
  is_directory: boolean;
  size: number | null;
  modified: number | null;
}

// 校验 path 必须为字符串。
function requirePath(path: unknown): string {
  if (typeof path !== "string") {
    throw createApiError("INVALID_ARGUMENT", "path must be a string", null);
  }
  return path;
}

// 非字符串内容按 JSON 序列化为字符串；undefined 与不可序列化值按参数错误拒绝。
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

// 按命名空间创建文件 API；wire 方法名为 `<namespace>.<method>`，字段 snake_case。
export function createFileApi(transport: PluginTransport, namespace: FileNamespace): FileApi {
  async function read(
    options: FileReadTextOptions | FileReadBinaryOptions,
  ): Promise<{ content: string } | { content: ArrayBuffer }> {
    const path = requirePath(options.path);
    if (options.responseType === "binary") {
      const response = await transport.requestWithPayload<{ byte_length: number }>(
        `${namespace}.read`,
        {
          path,
          response_type: "binary",
        },
      );
      if (response.payload === null) {
        throw createApiError("INTERNAL", "binary payload missing in response", null);
      }
      return { content: response.payload };
    }
    const result = await transport.request<{ content: string }>(`${namespace}.read`, { path });
    return { content: result.content };
  }

  async function write(options: FileWriteOptions): Promise<{ ok: true }> {
    const path = requirePath(options.path);
    if (options.content instanceof ArrayBuffer) {
      const result = await transport.requestBinary<{ ok: boolean }>(
        `${namespace}.write`,
        { path, content_type: "binary" },
        options.content,
      );
      if (result.ok !== true) {
        throw createApiError("INTERNAL", `unexpected ${namespace}.write result`, null);
      }
      return { ok: true };
    }
    const serialized = serializeFileContent(options.content);
    if (serialized === null) {
      throw createApiError("INVALID_ARGUMENT", `${namespace} content is not serializable`, null);
    }
    const result = await transport.request<{ ok: boolean }>(`${namespace}.write`, {
      path,
      content: serialized,
    });
    if (result.ok !== true) {
      throw createApiError("INTERNAL", `unexpected ${namespace}.write result`, null);
    }
    return { ok: true };
  }

  async function list(options: FileListOptions): Promise<{
    entries: FileEntry[];
    truncated: boolean;
  }> {
    const path = requirePath(options.path);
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
    const path = requirePath(options.path);
    const result = await transport.request<{ ok: boolean }>(`${namespace}.delete`, { path });
    if (result.ok !== true) {
      throw createApiError("INTERNAL", `unexpected ${namespace}.delete result`, null);
    }
    return { ok: true };
  }

  return {
    read: read as FileApi["read"],
    write,
    list,
    delete: remove,
  };
}
