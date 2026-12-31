// 源码导入上传 API：原始字节经宿主域 HTTP 端点写入全局缓存区，返回值直接是 staging_id。

import {
  IMPORT_BEGIN_PATH,
  IMPORT_FILE_PATH,
  IMPORT_UPLOAD_PATH,
} from "@cogx/shared/types/import_endpoints";
import { createHostError } from "./error";
import type { HostApiError } from "./error";
import type { HostTransport } from "./transport";

/// 上传进度：已上传字节与总字节。
export interface ImportUploadProgress {
  loaded: number;
  total: number;
}

/// 上传错误文案：由调用方传入本地化文本，缺省使用英文兜底。
export interface ImportUploadMessages {
  cancelled: string;
  requestFailed: string;
  badResponse: string;
  missingStaging: string;
  beginFailed: string;
  failedStatus: (status: number) => string;
}

/// 上传选项：进度回调、中止信号与可选错误文案。
export interface ImportUploadOptions {
  onProgress?: (progress: ImportUploadProgress) => void;
  signal?: AbortSignal;
  messages?: Partial<ImportUploadMessages>;
}

/// `import.upload_file` 入参：单个 zip 或 HTML 文件。
export interface ImportUploadFileParams {
  file: File;
  kind: "zip" | "html";
  options?: ImportUploadOptions;
}

/// 文件夹上传里的单个文件：相对路径与内容。
export interface ImportUploadDirectoryFile {
  path: string;
  file: File;
}

/// `import.upload_directory` 入参：文件夹名与文件列表。
export interface ImportUploadDirectoryParams {
  name: string;
  files: ImportUploadDirectoryFile[];
  options?: ImportUploadOptions;
}

/// 导入上传 API：通过宿主域 HTTP 端点上传原始字节，不走 WS 请求信封。
export interface ImportUploadApi {
  upload_file(params: ImportUploadFileParams): Promise<string>;
  upload_directory(params: ImportUploadDirectoryParams): Promise<string>;
}

const DEFAULT_MESSAGES: ImportUploadMessages = {
  cancelled: "upload cancelled",
  requestFailed: "upload request failed",
  badResponse: "upload response is not valid JSON",
  missingStaging: "upload response missing staging_id",
  beginFailed: "failed to begin directory upload",
  failedStatus: (status) => `upload failed with status ${status}`,
};

// 合并调用方文案与默认文案。
function resolveMessages(messages?: Partial<ImportUploadMessages>): ImportUploadMessages {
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

// 解析服务端 JSON 响应；非 JSON 对象返回 null。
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
function errorFromXhr(xhr: XMLHttpRequest, messages: ImportUploadMessages): HostApiError {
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
  options: ImportUploadOptions,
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

// 从响应对象里提取 staging_id；缺失时抛出对应文案错误。
function extractStagingId(result: { staging_id?: unknown }, missingMessage: string): string {
  if (typeof result.staging_id !== "string") {
    throw createHostError("INTERNAL", missingMessage);
  }
  return result.staging_id;
}

// 创建导入上传 API：使用宿主窗口令牌向本机 HTTP 端点上传原始字节。
export function createImportUploadApi(transport: HostTransport): ImportUploadApi {
  return {
    async upload_file(params: ImportUploadFileParams): Promise<string> {
      const options = params.options ?? {};
      const query = `kind=${encodeURIComponent(params.kind)}&name=${encodeURIComponent(params.file.name)}`;
      const result = await sendUploadRequest<{ staging_id?: unknown }>(
        transport.token,
        "POST",
        `${IMPORT_UPLOAD_PATH}?${query}`,
        params.file,
        "application/octet-stream",
        options,
      );
      const messages = resolveMessages(options.messages);
      return extractStagingId(result, messages.missingStaging);
    },

    async upload_directory(params: ImportUploadDirectoryParams): Promise<string> {
      const options = params.options ?? {};
      const messages = resolveMessages(options.messages);
      const beginResult = await sendUploadRequest<{ staging_id?: unknown }>(
        transport.token,
        "POST",
        `${IMPORT_BEGIN_PATH}?name=${encodeURIComponent(params.name)}`,
        null,
        null,
        { signal: options.signal, messages: options.messages },
      );
      const stagingId = extractStagingId(beginResult, messages.beginFailed);
      let totalBytes = 0;
      for (const entry of params.files) {
        totalBytes += entry.file.size;
      }
      let uploadedBefore = 0;
      options.onProgress?.({ loaded: 0, total: totalBytes });
      for (const entry of params.files) {
        const url = `${IMPORT_FILE_PATH}?staging_id=${encodeURIComponent(stagingId)}&path=${encodeURIComponent(entry.path)}`;
        await sendUploadRequest<Record<string, unknown>>(
          transport.token,
          "PUT",
          url,
          entry.file,
          "application/octet-stream",
          {
            signal: options.signal,
            messages: options.messages,
            onProgress: (progress) => {
              options.onProgress?.({
                loaded: uploadedBefore + progress.loaded,
                total: totalBytes > 0 ? totalBytes : progress.loaded,
              });
            },
          },
        );
        uploadedBefore += entry.file.size;
        options.onProgress?.({
          loaded: uploadedBefore,
          total: totalBytes > 0 ? totalBytes : uploadedBefore,
        });
      }
      return stagingId;
    },
  };
}
