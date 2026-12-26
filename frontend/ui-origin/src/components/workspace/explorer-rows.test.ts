// 资源管理器目录树扁平化单元测试：展开层级、加载态与未加载目录。

import { describe, expect, test } from "bun:test";
import type { WorkspaceFileEntry } from "@cogx/shared/types/WorkspaceFileEntry";
import { flattenExplorerRows } from "@src/components/workspace/explorer-rows";

// 构造测试目录条目。
function makeEntry(path: string, name: string, isDirectory: boolean): WorkspaceFileEntry {
  return {
    path,
    name,
    is_directory: isDirectory,
    size: isDirectory ? null : 1,
    modified: null,
  };
}

describe("explorer-rows", () => {
  // 覆盖：展开目录后子项按层级插入，未展开目录不展开子项，加载态跟随目录条目。
  test("flattens expanded directories with depth", () => {
    const entriesByDir: { [path: string]: WorkspaceFileEntry[] } = {
      "": [makeEntry(".hidden", ".hidden", true), makeEntry("readme.md", "readme.md", false)],
      ".hidden": [makeEntry(".hidden/a.txt", "a.txt", false)],
    };
    const rows = flattenExplorerRows(entriesByDir, { ".hidden": true }, { ".hidden": true });
    expect(rows.map((row) => [row.entry.name, row.depth, row.expanded, row.loading])).toEqual([
      [".hidden", 0, true, true],
      ["a.txt", 1, false, false],
      ["readme.md", 0, false, false],
    ]);
    const collapsed = flattenExplorerRows(entriesByDir, {}, {});
    expect(collapsed.map((row) => row.entry.name)).toEqual([".hidden", "readme.md"]);
  });

  // 覆盖：根目录尚未加载时返回空列表。
  test("returns empty rows before root loads", () => {
    expect(flattenExplorerRows({}, {}, {})).toEqual([]);
  });
});
