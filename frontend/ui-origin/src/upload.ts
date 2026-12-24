// 宿主前端的源码上传封装：用 XHR 流式发送 File 到本机 HTTP 缓存区并汇报读取进度。
// 上传与导入分离：本模块只负责把字节落进 `~/.cogx_global/cache/import/<staging_id>/`。

import { createHostError } from "@cogx/ui-api/error";
import type { HostApiError } from "@cogx/ui-api/error";
import { t } from "@src/i18n";

export type ImportUploadKind = "zip" | "html";

/// 上传进度：当前阶段、已上传文件数与字节数。
export interface UploadProgress {
  loaded: number;
  total: number;
}

/// 上传配置：宿主令牌、来源名与进度回调。
export interface UploadOptions {
  token: string;
  onProgress?: (progress: UploadProgress) => void;
  signal?: AbortSignal;
}

/// 文件夹上传里单个文件的相对路径与内容。
export interface DirectoryUploadFile {
  path: string;
  file: File;
}

/// 文件夹选择或拖入得到的原始条目：路径包含文件夹名前缀。
export interface RawFolderEntry {
  relativePath: string;
  file: File;
}

/// 归一化后的文件夹上传计划：文件夹名 + 去前缀的文件列表。
export interface FolderUploadPlan {
  folderName: string;
  files: DirectoryUploadFile[];
}

interface UploadHttpOptions extends UploadOptions {
  body?: File | null;
  contentType?: string;
}

// 按扩展名识别单文件上传类型：zip 或单个 HTML，其它返回 null。
export function detectSingleUploadKind(fileName: string): ImportUploadKind | null {
  const lower = fileName.toLowerCase();
  if (lower.endsWith(".zip")) {
    return "zip";
  }
  if (lower.endsWith(".html") || lower.endsWith(".htm")) {
    return "html";
  }
  return null;
}

// 规整上传相对路径：统一斜杠、去掉空段与 `.`，拒绝越界与隐藏条目。
export function filterRelativeUploadPath(raw: string): string | null {
  const replaced = raw.replace(/\\/g, "/");
  const parts = replaced.split("/");
  const segments: string[] = [];
  for (const part of parts) {
    if (part.length === 0 || part === ".") {
      continue;
    }
    if (part === "..") {
      return null;
    }
    if (part.startsWith(".")) {
      return null;
    }
    segments.push(part);
  }
  if (segments.length === 0) {
    return null;
  }
  if (segments[0] === "__MACOSX") {
    return null;
  }
  return segments.join("/");
}

// 把带文件夹名前缀的条目归一化为文件夹名 + 相对路径列表，跳过隐藏与无效条目。
export function normalizeFolderEntries(entries: RawFolderEntry[]): FolderUploadPlan {
  let folderName = "";
  const files: DirectoryUploadFile[] = [];
  for (const entry of entries) {
    const cleaned = filterRelativeUploadPath(entry.relativePath);
    if (cleaned === null) {
      continue;
    }
    const segments = cleaned.split("/");
    if (segments.length < 2) {
      continue;
    }
    if (folderName.length === 0) {
      folderName = segments[0] ?? "";
    }
    const inner = segments.slice(1).join("/");
    if (inner.length === 0) {
      continue;
    }
    files.push({ path: inner, file: entry.file });
  }
  return { folderName, files };
}

// 把导入失败结果转成面向用户的当前语言提示。
export function describeImportFailure(code: string | null, message: string | null): string {
  const text = message ?? "";
  if (text.includes("no index.html")) {
    return t("upload.failureNoIndex");
  }
  if (text.includes("__plugin_api")) {
    return t("upload.failureReserved");
  }
  if (text.length > 0) {
    return t("upload.failureWithMessage", { message: text });
  }
  if (code !== null && code.length > 0) {
    return t("upload.failureWithCode", { code });
  }
  return t("upload.failureDefault");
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
function errorFromXhr(xhr: XMLHttpRequest): HostApiError {
  const parsed = parseJsonObject(xhr.responseText);
  if (parsed !== null) {
    const code = typeof parsed["code"] === "string" ? parsed["code"] : "INTERNAL";
    const message =
      typeof parsed["message"] === "string"
        ? parsed["message"]
        : t("upload.uploadFailedStatus", { status: xhr.status });
    return createHostError(code, message);
  }
  return createHostError("INTERNAL", t("upload.uploadFailedStatus", { status: xhr.status }));
}

// 用 XHR 发送一次上传请求：File 原样流式发送，不上传进度回调由 upload.onprogress 驱动。
function sendUploadRequest<T>(method: string, url: string, options: UploadHttpOptions): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    if (options.signal !== undefined && options.signal.aborted) {
      reject(createHostError("DISCONNECTED", t("upload.uploadCancelled")));
      return;
    }
    const xhr = new XMLHttpRequest();
    xhr.open(method, url, true);
    xhr.setRequestHeader("Authorization", `Bearer ${options.token}`);
    if (options.contentType !== undefined) {
      xhr.setRequestHeader("Content-Type", options.contentType);
    }
    xhr.responseType = "text";
    if (options.onProgress !== undefined) {
      xhr.upload.addEventListener("progress", (event) => {
        const total = event.lengthComputable ? event.total : event.loaded;
        options.onProgress?.({ loaded: event.loaded, total });
      });
    }
    xhr.addEventListener("load", () => {
      if (xhr.status < 200 || xhr.status >= 300) {
        reject(errorFromXhr(xhr));
        return;
      }
      const parsed = parseJsonObject(xhr.responseText);
      if (parsed === null) {
        reject(createHostError("INTERNAL", t("upload.uploadBadResponse")));
        return;
      }
      resolve(parsed as T);
    });
    xhr.addEventListener("error", () => {
      reject(createHostError("DISCONNECTED", t("upload.uploadRequestFailed")));
    });
    xhr.addEventListener("abort", () => {
      reject(createHostError("DISCONNECTED", t("upload.uploadCancelled")));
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
    xhr.send(options.body ?? null);
  });
}

// 上传单个 zip 或 HTML 文件到缓存区，返回 staging_id。
export async function uploadSingleFile(
  file: File,
  kind: ImportUploadKind,
  options: UploadOptions,
): Promise<string> {
  const query = `kind=${encodeURIComponent(kind)}&name=${encodeURIComponent(file.name)}`;
  const result = await sendUploadRequest<{ staging_id?: unknown }>(
    "POST",
    `/__plugin_api/import/upload?${query}`,
    {
      token: options.token,
      onProgress: options.onProgress,
      signal: options.signal,
      body: file,
      contentType: "application/octet-stream",
    },
  );
  if (typeof result.staging_id !== "string") {
    throw createHostError("INTERNAL", t("upload.uploadMissingStaging"));
  }
  return result.staging_id;
}

// 上传整个文件夹到缓存区：先 begin 建立会话，再按顺序逐文件 PUT，汇报聚合进度。
export async function uploadDirectory(
  folderName: string,
  files: DirectoryUploadFile[],
  options: UploadOptions,
): Promise<string> {
  const begun = await sendUploadRequest<{ staging_id?: unknown }>(
    "POST",
    `/__plugin_api/import/begin?name=${encodeURIComponent(folderName)}`,
    { token: options.token, signal: options.signal, body: null },
  );
  if (typeof begun.staging_id !== "string") {
    throw createHostError("INTERNAL", t("upload.uploadBeginFailed"));
  }
  const stagingId = begun.staging_id;
  let totalBytes = 0;
  for (const entry of files) {
    totalBytes += entry.file.size;
  }
  let uploadedBefore = 0;
  options.onProgress?.({ loaded: 0, total: totalBytes });
  for (const entry of files) {
    const url = `/__plugin_api/import/file?staging_id=${encodeURIComponent(stagingId)}&path=${encodeURIComponent(entry.path)}`;
    await sendUploadRequest<Record<string, unknown>>("PUT", url, {
      token: options.token,
      signal: options.signal,
      body: entry.file,
      contentType: "application/octet-stream",
      onProgress: (progress) => {
        options.onProgress?.({
          loaded: uploadedBefore + progress.loaded,
          total: totalBytes > 0 ? totalBytes : progress.loaded,
        });
      },
    });
    uploadedBefore += entry.file.size;
    options.onProgress?.({
      loaded: uploadedBefore,
      total: totalBytes > 0 ? totalBytes : uploadedBefore,
    });
  }
  return stagingId;
}
