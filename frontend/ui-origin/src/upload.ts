// 宿主前端的源码上传封装：纯路径规整与上传编排，HTTP 传输统一交给 `api.file`。

import type { FileApi, FileUploadMessages } from "@cogx/ui-api";
import { t } from "@src/i18n";

export type ImportUploadKind = "zip" | "html";

/// 上传进度：已上传字节与总字节。
export interface UploadProgress {
  loaded: number;
  total: number;
}

/// 上传配置：进度回调与中止信号；令牌由 `api.file` 内部携带。
export interface UploadOptions {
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
  if (text.includes("no plugin or theme detected")) {
    return t("upload.failureNoCandidate");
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

// 组装当前语言的上传错误文案，交给 `api.file` 在传输失败时使用。
function uploadMessages(): FileUploadMessages {
  return {
    cancelled: t("upload.uploadCancelled"),
    requestFailed: t("upload.uploadRequestFailed"),
    badResponse: t("upload.uploadBadResponse"),
    missingStaging: t("upload.uploadMissingStaging"),
    beginFailed: t("upload.uploadBeginFailed"),
    failedStatus: (status) => t("upload.uploadFailedStatus", { status }),
  };
}

// 上传单个 zip 或 HTML 文件到缓存区，返回 staging_id。
export async function uploadSingleFile(
  fileApi: FileApi,
  file: File,
  kind: ImportUploadKind,
  options: UploadOptions,
): Promise<string> {
  return fileApi.upload_single({
    file,
    kind,
    options: {
      onProgress: options.onProgress,
      signal: options.signal,
      messages: uploadMessages(),
    },
  });
}

// 上传整个文件夹到缓存区：先建立会话，再按顺序逐文件上传并汇报聚合进度。
export async function uploadDirectory(
  fileApi: FileApi,
  folderName: string,
  files: DirectoryUploadFile[],
  options: UploadOptions,
): Promise<string> {
  const stagingId = await fileApi.begin_directory({
    name: folderName,
    options: {
      signal: options.signal,
      messages: uploadMessages(),
    },
  });
  let totalBytes = 0;
  for (const entry of files) {
    totalBytes += entry.file.size;
  }
  let uploadedBefore = 0;
  options.onProgress?.({ loaded: 0, total: totalBytes });
  for (const entry of files) {
    await fileApi.put_directory_file({
      staging_id: stagingId,
      path: entry.path,
      file: entry.file,
      options: {
        signal: options.signal,
        messages: uploadMessages(),
        onProgress: (progress) => {
          options.onProgress?.({
            loaded: uploadedBefore + progress.loaded,
            total: totalBytes > 0 ? totalBytes : progress.loaded,
          });
        },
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
