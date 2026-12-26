// 资源管理器目录树扁平化：按展开状态把各层条目展开成可见行，纯函数便于单测。

import type { WorkspaceFileEntry } from "@cogx/shared/types/WorkspaceFileEntry";

/// 目录树扁平化后的单行：条目、缩进层级、展开态与加载态。
export interface ExplorerRow {
  entry: WorkspaceFileEntry;
  depth: number;
  expanded: boolean;
  loading: boolean;
}

/// 把按目录缓存的条目按展开状态展开成可见行列表；未加载的目录不产生子行。
export function flattenExplorerRows(
  entriesByDir: { [path: string]: WorkspaceFileEntry[] },
  expanded: { [path: string]: boolean },
  loadingDirs: { [path: string]: boolean },
): ExplorerRow[] {
  const rows: ExplorerRow[] = [];
  function walk(dirPath: string, depth: number): void {
    const entries = entriesByDir[dirPath];
    if (entries === undefined) {
      return;
    }
    for (const entry of entries) {
      const isExpanded = expanded[entry.path] === true;
      rows.push({
        entry,
        depth,
        expanded: isExpanded,
        loading: loadingDirs[entry.path] === true,
      });
      if (entry.is_directory && isExpanded) {
        walk(entry.path, depth + 1);
      }
    }
  }
  walk("", 0);
  return rows;
}
