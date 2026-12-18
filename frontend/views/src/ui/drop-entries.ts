// 浏览器原生拖放条目解析：把 DataTransfer 里的文件与文件夹整理成上传任务输入。
//
// 拖入文件夹时递归遍历目录项并保留相对路径；隐藏条目与 `__MACOSX` 由路径规整过滤。

import type {
  DirectoryUploadFile,
  FolderUploadPlan,
  ImportUploadKind,
  RawFolderEntry,
} from "@src/api/upload";
import { detectSingleUploadKind, normalizeFolderEntries } from "@src/api/upload";

/// 单个拖入文件：uploadKind 为空表示不支持的类型，由调用方提示。
export interface DroppedFileEntry {
  kind: "file";
  file: File;
  uploadKind: ImportUploadKind | null;
}

/// 单个拖入文件夹：files 可能为空，由调用方决定是否提示。
export interface DroppedFolderEntry {
  kind: "folder";
  folderName: string;
  files: DirectoryUploadFile[];
}

export type DroppedEntry = DroppedFileEntry | DroppedFolderEntry;

// 用回调式 FileSystemFileEntry.file 读取拖入的文件对象。
function readFileEntry(entry: FileSystemFileEntry): Promise<File> {
  return new Promise<File>((resolve, reject) => {
    entry.file(
      (file) => resolve(file),
      (error) => reject(error),
    );
  });
}

// 递归遍历拖入的文件夹，收集带文件夹名前缀的相对路径与文件内容。
async function collectDirectoryEntries(
  entry: FileSystemDirectoryEntry,
  prefix: string,
  output: RawFolderEntry[],
): Promise<void> {
  const reader = entry.createReader();
  while (true) {
    const batch = await new Promise<FileSystemEntry[]>((resolve, reject) => {
      reader.readEntries(
        (entries) => resolve(entries),
        (error) => reject(error),
      );
    });
    if (batch.length === 0) {
      break;
    }
    for (const child of batch) {
      if (child.isFile) {
        const file = await readFileEntry(child as FileSystemFileEntry);
        output.push({ relativePath: `${prefix}/${child.name}`, file });
        continue;
      }
      if (child.isDirectory) {
        await collectDirectoryEntries(
          child as FileSystemDirectoryEntry,
          `${prefix}/${child.name}`,
          output,
        );
      }
    }
  }
}

/// 解析一次拖放事件的数据：优先遍历目录项，环境不支持时回退到 `data.files`。
export async function collectDroppedEntries(data: DataTransfer): Promise<DroppedEntry[]> {
  const result: DroppedEntry[] = [];
  const entries: FileSystemEntry[] = [];
  for (const item of Array.from(data.items)) {
    if (typeof item.webkitGetAsEntry !== "function") {
      continue;
    }
    const entry = item.webkitGetAsEntry();
    if (entry !== null) {
      entries.push(entry);
    }
  }
  if (entries.length > 0) {
    for (const entry of entries) {
      if (entry.isFile) {
        const file = await readFileEntry(entry as FileSystemFileEntry);
        result.push({ kind: "file", file, uploadKind: detectSingleUploadKind(file.name) });
        continue;
      }
      if (entry.isDirectory) {
        const collected: RawFolderEntry[] = [];
        await collectDirectoryEntries(entry as FileSystemDirectoryEntry, entry.name, collected);
        const plan: FolderUploadPlan = normalizeFolderEntries(collected);
        result.push({
          kind: "folder",
          folderName: plan.folderName.length > 0 ? plan.folderName : entry.name,
          files: plan.files,
        });
      }
    }
    return result;
  }
  for (const file of Array.from(data.files)) {
    result.push({ kind: "file", file, uploadKind: detectSingleUploadKind(file.name) });
  }
  return result;
}
