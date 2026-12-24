// 文件传输域：导入文件的原始字节通过宿主域 HTTP 端点上传，不走 WS 请求信封。

import { createHostError } from "@cogx/ui-api/error";
import type { HostApiError } from "@cogx/ui-api/error";
import type { HostTransport } from "@cogx/ui-api/transport";

/// 上传进度：已上传字节与总字节。
export interface FileUploadProgress {
  loaded: number;
  total: number;
}

/// 文件上传错误文案：由调用方传入本地化文本，缺省使用英文兜底。
export interface FileUploadMessages {
  cancelled: string;
  requestFailed: string;
  badResponse: string;
  missingStaging: string;
  beginFailed: string;
  failedStatus: (status: number) => string;
}

/// 文件上传选项：进度回调、中止信号与可选错误文案。
export interface FileUploadOptions {
  onProgress?: (progress: FileUploadProgress) => void;
  signal?: AbortSignal;
  messages?: Partial<FileUploadMessages>;
}

/// 文件传输域 API。
export interface FileApi {
  uploadSingle(file: File, kind: "zip" | "html", options?: FileUploadOptions): Promise<string>;
  beginDirectory(name: string, options?: FileUploadOptions): Promise<string>;
  putDirectoryFile(
    stagingId: string,
    path: string,
    file: File,
    options?: FileUploadOptions,
  ): Promise<void>;
}

const DEFAULT_MESSAGES: FileUploadMessages = {
  cancelled: "upload cancelled",
  requestFailed: "upload request failed",
  badResponse: "upload response is not valid JSON",
  missingStaging: "upload response missing staging_id",
  beginFailed: "failed to begin directory upload",
  failedStatus: (status) => `upload failed with status ${status}`,
};

// 合并调用方文案与默认文案。
function resolveMessages(messages?: Partial<FileUploadMessages>): FileUploadMessages {
  if (messages === undefined) {
    return DEFAULT_MESSAGES;
  }
  return {
    cancelled: messages.cancelled ?? DEFAULT_MESSAGES.cancelled,
    requestFailed: messages.requestFailed ?? DEFAULT_MESSAGES.requestFailed,
    badResponse: messages.badResponse ?? DEFAULT_MESSAGES.badResponse,
    missingStaging: messages.missingStaging ?? DEFAULT_MESSAGES.missingStaging,
    beginFailed: messages.beginFailed ?? DEFAULT_MESSAGES.beginFailed,
    failedStatus: messages.failedStatus ?? DEFAULT_MESSAGES.failedStatus,
  };
}

// 解析服务端 JSON 响应；非 JSON 返回 null。
function parseJsonObject(text: string): Record<string, unknown> | null {
  try {
    const parsed: unknown = JSON.parse(text);
    if (typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)) {
      return parsed as Record<string, unknown>;
    }
  } catch {
    return null;
  }
  return null;
}

// 从失败响应提取宿主错误结构，缺失字段时回退通用文案。
function errorFromXhr(xhr: XMLHttpRequest, messages: FileUploadMessages): HostApiError {
  const parsed = parseJsonObject(xhr.responseText);
  if (parsed !== null) {
    const code = typeof parsed["code"] === "string" ? parsed["code"] : "INTERNAL";
    const message =
      typeof parsed["message"] === "string" ? parsed["message"] : messages.failedStatus(xhr.status);
    return createHostError(code, message);
  }
  return createHostError("INTERNAL", messages.failedStatus(xhr.status));
}

// 发送一次上传请求：File 原样流式发送，进度由 xhr.upload.onprogress 驱动。
function sendUploadRequest<T>(
  token: string,
  method: string,
  url: string,
  body: File | null,
  contentType: string | null,
  options: FileUploadOptions,
): Promise<T> {
  const messages = resolveMessages(options.messages);
  return new Promise<T>((resolve, reject) => {
    if (options.signal !== undefined && options.signal.aborted) {
      reject(createHostError("DISCONNECTED", messages.cancelled));
      return;
    }
    const xhr = new XMLHttpRequest();
    xhr.open(method, url, true);
    xhr.setRequestHeader("Authorization", `Bearer ${token}`);
    if (contentType !== null) {
      xhr.setRequestHeader("Content-Type", contentType);
    }
    xhr.responseType = "text";
    if (options.onProgress !== undefined) {
      const onProgress = options.onProgress;
      xhr.upload.addEventListener("progress", (event) => {
        const total = event.lengthComputable ? event.total : event.loaded;
        onProgress({ loaded: event.loaded, total });
      });
    }
    xhr.addEventListener("load", () => {
      if (xhr.status < 200 || xhr.status >= 300) {
        reject(errorFromXhr(xhr, messages));
        return;
      }
      const parsed = parseJsonObject(xhr.responseText);
      if (parsed === null) {
        reject(createHostError("INTERNAL", messages.badResponse));
        return;
      }
      resolve(parsed as T);
    });
    xhr.addEventListener("error", () => {
      reject(createHostError("DISCONNECTED", messages.requestFailed));
    });
    xhr.addEventListener("abort", () => {
      reject(createHostError("DISCONNECTED", messages.cancelled));
    });
    if (options.signal !== undefined) {
      options.signal.addEventListener(
        "abort",
        () => {
          xhr.abort();
        },
        { once: true },
      );
    }
    xhr.send(body);
  });
}

// 创建文件传输域客户端：使用宿主窗口令牌向本机 HTTP 端点上传原始字节。
export function createFileApi(transport: HostTransport): FileApi {
  return {
    async uploadSingle(file: File, kind: "zip" | "html", options: FileUploadOptions = {}) {
      const query = `kind=${encodeURIComponent(kind)}&name=${encodeURIComponent(file.name)}`;
      const result = await sendUploadRequest<{ staging_id?: unknown }>(
        transport.token,
        "POST",
        `/__plugin_api/import/upload?${query}`,
        file,
        "application/octet-stream",
        options,
      );
      if (typeof result.staging_id !== "string") {
        const messages = resolveMessages(options.messages);
        throw createHostError("INTERNAL", messages.missingStaging);
      }
      return result.staging_id;
    },

    async beginDirectory(name: string, options: FileUploadOptions = {}) {
      const result = await sendUploadRequest<{ staging_id?: unknown }>(
        transport.token,
        "POST",
        `/__plugin_api/import/begin?name=${encodeURIComponent(name)}`,
        null,
        null,
        options,
      );
      if (typeof result.staging_id !== "string") {
        const messages = resolveMessages(options.messages);
        throw createHostError("INTERNAL", messages.beginFailed);
      }
      return result.staging_id;
    },

    async putDirectoryFile(
      stagingId: string,
      path: string,
      file: File,
      options: FileUploadOptions = {},
    ): Promise<void> {
      const url = `/__plugin_api/import/file?staging_id=${encodeURIComponent(stagingId)}&path=${encodeURIComponent(path)}`;
      await sendUploadRequest<Record<string, unknown>>(
        transport.token,
        "PUT",
        url,
        file,
        "application/octet-stream",
        options,
      );
    },
  };
}
