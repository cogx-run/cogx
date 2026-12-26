// 标签拖动排序：按目标位置移动标签标识，纯函数便于单测。

/// 把 sourceId 移动到 targetId 所在位置，返回新顺序；无效拖动或原地不动返回 null。
export function reorderTabIds(ids: string[], sourceId: string, targetId: string): string[] | null {
  if (sourceId === targetId) {
    return null;
  }
  const fromIndex = ids.indexOf(sourceId);
  const toIndex = ids.indexOf(targetId);
  if (fromIndex < 0 || toIndex < 0) {
    return null;
  }
  const moved = ids[fromIndex];
  if (moved === undefined) {
    return null;
  }
  const next = ids.slice();
  next.splice(fromIndex, 1);
  next.splice(toIndex, 0, moved);
  return next;
}
