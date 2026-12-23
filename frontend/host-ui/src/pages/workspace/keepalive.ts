// 工作区 Dock 标签保活策略：记录最近使用顺序，超过上限时选出最久未用的 iframe 回收。

/// Dock 页面保活上限：最多同时保留 8 个插件 iframe。
export const DOCK_KEEPALIVE_LIMIT = 8;

/// 保活用最近使用记录：插件标识为键，单调递增的访问序号为值。
export class DockKeepalive {
  private readonly lastUsed = new Map<string, number>();
  private clock = 0;

  /// 标记插件页面刚被访问；同一插件重复访问会刷新到最新位置。
  touch(pluginId: string): void {
    this.clock += 1;
    this.lastUsed.set(pluginId, this.clock);
  }

  /// 移除已销毁的插件页面记录。
  remove(pluginId: string): void {
    this.lastUsed.delete(pluginId);
  }

  /// 当前保留的页面数量。
  size(): number {
    return this.lastUsed.size;
  }

  /// 当前保留的插件标识集合，供状态核对。
  ids(): string[] {
    return Array.from(this.lastUsed.keys());
  }

  /// 超出上限时返回最久未用的插件标识；当前激活页不参与回收。
  pickEviction(activePluginId: string | null, limit: number = DOCK_KEEPALIVE_LIMIT): string | null {
    if (this.lastUsed.size <= limit) {
      return null;
    }
    let candidate: string | null = null;
    let oldest = Number.POSITIVE_INFINITY;
    for (const [pluginId, usedAt] of this.lastUsed) {
      if (pluginId === activePluginId) {
        continue;
      }
      if (usedAt < oldest) {
        oldest = usedAt;
        candidate = pluginId;
      }
    }
    return candidate;
  }
}
