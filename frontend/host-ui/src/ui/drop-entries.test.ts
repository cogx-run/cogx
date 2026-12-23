// 拖放条目解析单元测试：覆盖文件回退、文件夹递归遍历与不支持类型识别。

import { describe, expect, test } from "bun:test";

import { collectDroppedEntries } from "@src/ui/drop-entries";

// 构造只实现 file 回调的假文件目录项。
function fakeFileEntry(file: File): FileSystemFileEntry {
  return {
    isFile: true,
    isDirectory: false,
    name: file.name,
    file: (success: (value: File) => void) => {
      success(file);
    },
  } as unknown as FileSystemFileEntry;
}

// 构造一次返回全部子项、下一次返回空的假文件夹项。
function fakeDirectoryEntry(name: string, children: FileSystemEntry[]): FileSystemDirectoryEntry {
  let delivered = false;
  return {
    isFile: false,
    isDirectory: true,
    name,
    createReader: () => ({
      readEntries: (success: (entries: FileSystemEntry[]) => void) => {
        if (delivered) {
          success([]);
          return;
        }
        delivered = true;
        success(children);
      },
    }),
  } as unknown as FileSystemDirectoryEntry;
}

// 用最小对象模拟 DataTransfer。
function fakeTransfer(entries: FileSystemEntry[], files: File[] = []): DataTransfer {
  const items = entries.map((entry) => ({
    webkitGetAsEntry: () => entry,
  }));
  return { items, files } as unknown as DataTransfer;
}

// 覆盖：环境不提供目录项时回退 data.files，并识别支持的上传类型。
describe("collectDroppedEntries 回退文件列表", () => {
  // 覆盖：按拖入项类型与后缀识别 zip、html 与不支持项。
  test("识别 zip、html 与不支持类型", async () => {
    const zip = new File(["zip"], "bundle.zip");
    const unsupported = new File(["txt"], "notes.txt");
    const entries = await collectDroppedEntries(fakeTransfer([], [zip, unsupported]));
    expect(entries.length).toBe(2);
    const first = entries[0];
    const second = entries[1];
    expect(first?.kind).toBe("file");
    expect(second?.kind).toBe("file");
    if (first?.kind === "file") {
      expect(first.uploadKind).toBe("zip");
    }
    if (second?.kind === "file") {
      expect(second.uploadKind).toBeNull();
    }
  });
});

// 覆盖：拖入文件夹递归收集相对路径并跳过隐藏条目。
describe("collectDroppedEntries 文件夹遍历", () => {
  // 覆盖：递归读取目录并过滤隐藏文件与目录。
  test("递归目录并过滤隐藏文件", async () => {
    const indexFile = new File(["<html></html>"], "index.html");
    const appFile = new File(["js"], "app.js");
    const hiddenFile = new File(["x"], ".DS_Store");
    const assetsDir = fakeDirectoryEntry("assets", [
      fakeFileEntry(appFile),
      fakeFileEntry(hiddenFile),
    ]);
    const pluginDir = fakeDirectoryEntry("我的插件", [fakeFileEntry(indexFile), assetsDir]);
    const entries = await collectDroppedEntries(fakeTransfer([pluginDir]));
    expect(entries.length).toBe(1);
    const folder = entries[0];
    expect(folder?.kind).toBe("folder");
    if (folder?.kind === "folder") {
      expect(folder.folderName).toBe("我的插件");
      expect(folder.files.map((item) => item.path)).toEqual(["index.html", "assets/app.js"]);
      expect(folder.files[1]?.file.name).toBe("app.js");
    }
  });

  // 覆盖：拖入顶层文件时按扩展名识别 zip/html 上传类型。
  test("拖入顶层文件识别上传类型", async () => {
    const htmlFile = new File(["<html></html>"], "page.htm");
    const entries = await collectDroppedEntries(fakeTransfer([fakeFileEntry(htmlFile)]));
    expect(entries.length).toBe(1);
    const entry = entries[0];
    expect(entry?.kind).toBe("file");
    if (entry?.kind === "file") {
      expect(entry.uploadKind).toBe("html");
      expect(entry.file.name).toBe("page.htm");
    }
  });
});
