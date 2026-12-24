// 程序坞数据模型：合并插件与预设、按 dock.json items 排序并支持重排回写。

import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";

/// 程序坞中的一个可见入口。
export type DockEntry =
  | {
      kind: "plugin";
      id: string;
      key: string;
      title: string;
      plugin: PluginViewModel;
    }
  | {
      kind: "preset";
      id: string;
      key: string;
      title: string;
      preset: PresetView;
    };

/// 生成排序键：插件与预设共用同一命名空间。
export function dockKey(kind: "plugin" | "preset", id: string): string {
  return `${kind}:${id}`;
}

/// 全部可停留入口：已安装、已收藏且启用的插件（无论形态）与全部预设；顺序按 dock.items 优先，余下按清单顺序追加。
export function buildAllDockEntries(
  plugins: PluginViewModel[],
  presets: PresetView[],
  items: DockItem[],
): DockEntry[] {
  const available: DockEntry[] = [];
  const byKey = new Map<string, DockEntry>();
  for (const plugin of plugins) {
    if (!plugin.installed || !plugin.favorited || !plugin.enabled) {
      continue;
    }
    const entry: DockEntry = {
      kind: "plugin",
      id: plugin.plugin_id,
      key: dockKey("plugin", plugin.plugin_id),
      title: plugin.title,
      plugin,
    };
    available.push(entry);
    byKey.set(entry.key, entry);
  }
  for (const preset of presets) {
    const entry: DockEntry = {
      kind: "preset",
      id: preset.preset_id,
      key: dockKey("preset", preset.preset_id),
      title: preset.name,
      preset,
    };
    available.push(entry);
    byKey.set(entry.key, entry);
  }
  const ordered: DockEntry[] = [];
  const used = new Set<string>();
  for (const item of items) {
    const key = dockKey(item.kind, item.id);
    const entry = byKey.get(key);
    if (entry === undefined || used.has(key)) {
      continue;
    }
    used.add(key);
    ordered.push(entry);
  }
  for (const entry of available) {
    if (used.has(entry.key)) {
      continue;
    }
    used.add(entry.key);
    ordered.push(entry);
  }
  return ordered;
}

/// 可见项：在全部可停留入口中过滤掉 hidden 集合里的条目。
export function buildDockEntries(
  plugins: PluginViewModel[],
  presets: PresetView[],
  items: DockItem[],
  hidden: DockItem[] = [],
): DockEntry[] {
  const all = buildAllDockEntries(plugins, presets, items);
  const hiddenKeys = new Set<string>();
  for (const item of hidden) {
    hiddenKeys.add(dockKey(item.kind, item.id));
  }
  if (hiddenKeys.size === 0) {
    return all;
  }
  return all.filter((entry) => !hiddenKeys.has(entry.key));
}

/// 把重排后的可见项转回 dock.json items，未在可见项中的旧条目保留在末尾。
export function buildDockItemsAfterReorder(ordered: DockEntry[], existing: DockItem[]): DockItem[] {
  const result: DockItem[] = [];
  const seen = new Set<string>();
  for (const entry of ordered) {
    const key = dockKey(entry.kind, entry.id);
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    result.push({ kind: entry.kind, id: entry.id });
  }
  for (const item of existing) {
    const key = dockKey(item.kind, item.id);
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    result.push(item);
  }
  return result;
}

/// 在列表里把指定条目移动 delta 位（控制中心上下移按钮复用）。
export function moveDockEntry(entries: DockEntry[], key: string, delta: number): DockEntry[] {
  const index = entries.findIndex((entry) => entry.key === key);
  if (index < 0) {
    return entries;
  }
  const target = index + delta;
  if (target < 0 || target >= entries.length) {
    return entries;
  }
  const next = entries.slice();
  const moved = next.splice(index, 1)[0];
  if (moved === undefined) {
    return entries;
  }
  next.splice(target, 0, moved);
  return next;
}
