// 插件坞数据模型：合并插件、分屏预设与程序启动器，按 dock.json 排序、分类分组与归属读写。

import type { DockCategory } from "@cogx/shared/types/DockCategory";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { launcherIconUrl } from "@src/ui/launcher-icon";

/// 默认分类标签标识：插件、Weblet、分屏预设、程序启动器，固定存在且不可删除。
export const DEFAULT_DOCK_CATEGORY_IDS = ["plugin", "weblet", "preset", "launcher"] as const;

/// 默认分类标签标识联合类型。
export type DockDefaultCategoryId = (typeof DEFAULT_DOCK_CATEGORY_IDS)[number];

/// 插件坞中的一个可见入口。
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
    }
  | {
      kind: "launcher";
      id: string;
      key: string;
      title: string;
      launcher: LauncherView;
    };

/// 插件坞分类分组：分类标识与该分类下的条目（保持排序顺序）。
export interface DockGroup {
  categoryId: string;
  entries: DockEntry[];
}

/// 生成排序键：插件、预设与程序启动器共用同一命名空间。
export function dockKey(kind: "plugin" | "preset" | "launcher", id: string): string {
  return `${kind}:${id}`;
}

/// 条目默认分类：普通插件归插件、Weblet 归 Weblet、预设归分屏预设、程序启动器归程序启动器。
export function dockEntryDefaultCategory(entry: DockEntry): DockDefaultCategoryId {
  if (entry.kind === "plugin") {
    return entry.plugin.is_weblet ? "weblet" : "plugin";
  }
  if (entry.kind === "preset") {
    return "preset";
  }
  return "launcher";
}

/// 全部可停留入口：已添加且启用的插件、全部预设，以及用户明确加入 dock.items 的程序启动器（含内置）；
/// 顺序按 dock.items 优先，未列入 items 的插件与预设按清单顺序追加，未列入 items 的程序启动器不显示。
export function buildAllDockEntries(
  plugins: PluginViewModel[],
  presets: PresetView[],
  launchers: LauncherView[],
  items: DockItem[],
): DockEntry[] {
  const available: DockEntry[] = [];
  const byKey = new Map<string, DockEntry>();
  for (const plugin of plugins) {
    if (!plugin.installed || !plugin.added || !plugin.enabled) {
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
  for (const launcher of launchers) {
    const entry: DockEntry = {
      kind: "launcher",
      id: launcher.launcher_id,
      key: dockKey("launcher", launcher.launcher_id),
      title: launcher.name,
      launcher,
    };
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
  launchers: LauncherView[],
  items: DockItem[],
  hidden: DockItem[] = [],
): DockEntry[] {
  const all = buildAllDockEntries(plugins, presets, launchers, items);
  const hiddenKeys = new Set<string>();
  for (const item of hidden) {
    hiddenKeys.add(dockKey(item.kind, item.id));
  }
  if (hiddenKeys.size === 0) {
    return all;
  }
  return all.filter((entry) => !hiddenKeys.has(entry.key));
}

/// 判断两个排序项是否指向同一条目。
function sameDockItem(left: DockItem, right: DockItem): boolean {
  return left.kind === right.kind && left.id === right.id;
}

/// 判断程序启动器是否已主动加入插件坞：只有 dock.items 明确包含时才视为已添加。
export function isDockLauncherAdded(config: DockConfig, launcherId: string): boolean {
  return config.items.some((item) => item.kind === "launcher" && item.id === launcherId);
}

/// 把程序启动器加入插件坞：追加到 dock.items 末尾并清除该条目的隐藏状态。
export function withDockLauncherAdded(config: DockConfig, launcherId: string): DockConfig {
  const item: DockItem = { kind: "launcher", id: launcherId };
  const exists = config.items.some((existing) => sameDockItem(existing, item));
  return {
    ...config,
    items: exists ? config.items : [...config.items, item],
    hidden: config.hidden.filter((existing) => !sameDockItem(existing, item)),
  };
}

/// 把程序启动器移出插件坞：同步清理排序、隐藏与分类归属记录。
export function withDockLauncherRemoved(config: DockConfig, launcherId: string): DockConfig {
  const item: DockItem = { kind: "launcher", id: launcherId };
  return {
    ...config,
    items: config.items.filter((existing) => !sameDockItem(existing, item)),
    hidden: config.hidden.filter((existing) => !sameDockItem(existing, item)),
    assignments: config.assignments.filter((assignment) => !sameDockItem(assignment.item, item)),
  };
}

/// 条目是否被隐藏。
export function isDockEntryHidden(config: DockConfig, entry: DockEntry): boolean {
  return config.hidden.some((item) => item.kind === entry.kind && item.id === entry.id);
}

/// 条目归属的自定义分类标识；未归属返回 null。
export function dockEntryCustomCategory(config: DockConfig, entry: DockEntry): string | null {
  const known = new Set(config.categories.map((category) => category.category_id));
  const found = config.assignments.find(
    (assignment) =>
      assignment.item.kind === entry.kind &&
      assignment.item.id === entry.id &&
      known.has(assignment.category_id),
  );
  return found?.category_id ?? null;
}

/// 条目的有效分类：归属自定义分类时独占该分类，否则按类型归入默认分类。
export function dockEntryEffectiveCategory(config: DockConfig, entry: DockEntry): string {
  return dockEntryCustomCategory(config, entry) ?? dockEntryDefaultCategory(entry);
}

/// 分类标签完整顺序：按用户顺序排列默认分类与自定义分类，缺失的默认分类与自定义分类补齐到末尾；旧数据里的隐藏标识被忽略。
export function dockCategoryOrder(config: DockConfig): string[] {
  const known = new Set<string>(DEFAULT_DOCK_CATEGORY_IDS);
  for (const category of config.categories) {
    known.add(category.category_id);
  }
  const result: string[] = [];
  for (const id of config.category_order) {
    if (known.has(id) && !result.includes(id)) {
      result.push(id);
    }
  }
  for (const id of DEFAULT_DOCK_CATEGORY_IDS) {
    if (!result.includes(id)) {
      result.push(id);
    }
  }
  for (const category of config.categories) {
    if (!result.includes(category.category_id)) {
      result.push(category.category_id);
    }
  }
  return result;
}

/// 条目是否属于指定分类：隐藏条目不属于任何分类；其余条目只属于有效分类（单选独占）。
export function dockEntryBelongsToCategory(
  config: DockConfig,
  entry: DockEntry,
  categoryId: string,
): boolean {
  if (isDockEntryHidden(config, entry)) {
    return false;
  }
  return dockEntryEffectiveCategory(config, entry) === categoryId;
}

/// 按分类筛选条目，保持原有顺序；隐藏条目不会出现在任何分类中。
export function filterDockEntriesByCategory(
  entries: DockEntry[],
  categoryId: string,
  config: DockConfig,
): DockEntry[] {
  return entries.filter((entry) => dockEntryBelongsToCategory(config, entry, categoryId));
}

/// 两个条目是否属于同一分类（供拖拽排序判断组内移动）。
export function sameDockCategory(config: DockConfig, left: DockEntry, right: DockEntry): boolean {
  return dockEntryEffectiveCategory(config, left) === dockEntryEffectiveCategory(config, right);
}

/// 分类标签去重排序后的条目分组：只含非空分类，按 category_order 排列，隐藏条目不出现在任何分组。
export function groupDockEntries(entries: DockEntry[], config: DockConfig): DockGroup[] {
  const visible = entries.filter((entry) => !isDockEntryHidden(config, entry));
  const groups: DockGroup[] = [];
  for (const categoryId of dockCategoryOrder(config)) {
    const groupEntries = visible.filter((entry) =>
      dockEntryBelongsToCategory(config, entry, categoryId),
    );
    if (groupEntries.length === 0) {
      continue;
    }
    groups.push({ categoryId, entries: groupEntries });
  }
  return groups;
}

/// 解析当前激活的分类分组：选中分类仍在非空分组中则保持，否则回退到第一个非空分组；没有分组返回 null。
export function resolveActiveDockGroup(
  groups: DockGroup[],
  activeCategoryId: string | null,
): DockGroup | null {
  const found = groups.find((group) => group.categoryId === activeCategoryId);
  if (found !== undefined) {
    return found;
  }
  return groups[0] ?? null;
}

/// 设置条目的分类归属（单选独占）：null 清除自定义归属回到默认分类，否则移入指定的自定义分类。
export function withDockEntryCategory(
  config: DockConfig,
  entry: DockEntry,
  categoryId: string | null,
): DockConfig {
  const item: DockItem = { kind: entry.kind, id: entry.id };
  const assignments = config.assignments.filter((existing) => !sameDockItem(existing.item, item));
  const known = config.categories.some((category) => category.category_id === categoryId);
  if (categoryId !== null && known) {
    assignments.push({ item, category_id: categoryId });
  }
  return { ...config, assignments };
}

/// 设置条目隐藏状态（独立可见性开关，不影响分类归属）。
export function withDockEntryHidden(
  config: DockConfig,
  entry: DockEntry,
  hidden: boolean,
): DockConfig {
  const item: DockItem = { kind: entry.kind, id: entry.id };
  const nextHidden = config.hidden.filter((existing) => !sameDockItem(existing, item));
  if (hidden) {
    nextHidden.push(item);
  }
  return { ...config, hidden: nextHidden };
}

/// 新增自定义分类：追加到分类列表与标签顺序末尾。
export function withDockCategoryAdded(config: DockConfig, category: DockCategory): DockConfig {
  return {
    ...config,
    categories: [...config.categories, category],
    category_order: [...dockCategoryOrder(config), category.category_id],
  };
}

/// 删除自定义分类：同步清理该分类的归属与顺序。
export function withDockCategoryRemoved(config: DockConfig, categoryId: string): DockConfig {
  return {
    ...config,
    categories: config.categories.filter((category) => category.category_id !== categoryId),
    category_order: config.category_order.filter((id) => id !== categoryId),
    assignments: config.assignments.filter((assignment) => assignment.category_id !== categoryId),
  };
}

/// 把分类标签从 sourceId 拖到 targetId 的位置，返回新的标签顺序；找不到或相同返回 null。
export function reorderCategoryOrder(
  order: string[],
  sourceId: string,
  targetId: string,
): string[] | null {
  if (sourceId === targetId) {
    return null;
  }
  const fromIndex = order.indexOf(sourceId);
  const toIndex = order.indexOf(targetId);
  if (fromIndex < 0 || toIndex < 0) {
    return null;
  }
  const next = order.slice();
  const moved = next.splice(fromIndex, 1)[0];
  if (moved === undefined) {
    return null;
  }
  next.splice(toIndex, 0, moved);
  return next;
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

/// 判断插件坞条目是否为当前激活的插件或预设。
export function dockEntryIsActive(
  entry: DockEntry,
  activePluginId: string | null,
  activePresetId: string | null,
): boolean {
  if (entry.kind === "plugin") {
    return entry.id === activePluginId;
  }
  if (entry.kind === "preset") {
    return entry.id === activePresetId;
  }
  return false;
}

/// 判断插件坞条目对应的插件或预设实例是否正在运行；程序启动器无运行态。
export function dockEntryIsRunning(entry: DockEntry): boolean {
  if (entry.kind === "plugin") {
    return entry.plugin.running;
  }
  if (entry.kind === "preset") {
    return entry.preset.running;
  }
  return false;
}

/// 取插件坞条目的图标地址；预设或缺少图标返回 null。
export function dockEntryIconUrl(entry: DockEntry): string | null {
  if (entry.kind === "plugin") {
    return pluginIconUrl(entry.plugin);
  }
  if (entry.kind === "launcher") {
    return launcherIconUrl(entry.launcher.icon);
  }
  return null;
}

/// 按源与目标键重排可见条目；找不到或相同返回 null。
export function reorderDockEntries(
  entries: DockEntry[],
  sourceKey: string,
  targetKey: string,
): DockEntry[] | null {
  if (sourceKey === targetKey) {
    return null;
  }
  const fromIndex = entries.findIndex((entry) => entry.key === sourceKey);
  const toIndex = entries.findIndex((entry) => entry.key === targetKey);
  if (fromIndex < 0 || toIndex < 0) {
    return null;
  }
  const next = entries.slice();
  const moved = next.splice(fromIndex, 1)[0];
  if (moved === undefined) {
    return null;
  }
  next.splice(toIndex, 0, moved);
  return next;
}

/// 插件坞卡片状态标签：不含文案，由视图层按当前语言映射。
export interface DockEntryTag {
  kind: "running" | "mode" | "weblet" | "preset";
  mode?: "dock" | "solo" | "wallpaper";
  presetName?: string;
}

/// 计算卡片状态标签：运行中仅显示“运行中”，形态固定显示（运行中取当前形态，未运行取默认形态）；程序启动器无状态标签。
export function dockEntryTags(entry: DockEntry, presetName?: string | null): DockEntryTag[] {
  if (entry.kind === "plugin") {
    const plugin = entry.plugin;
    const tags: DockEntryTag[] = [];
    if (plugin.running) {
      tags.push({ kind: "running" });
    }
    const mode =
      plugin.running && plugin.running_mode !== null ? plugin.running_mode : plugin.default_mode;
    tags.push({ kind: "mode", mode });
    if (plugin.running && plugin.running_preset_id !== null) {
      tags.push({
        kind: "preset",
        presetName: presetName ?? plugin.running_preset_id,
      });
    }
    if (plugin.is_weblet) {
      tags.push({ kind: "weblet" });
    }
    return tags;
  }
  if (entry.kind === "launcher") {
    return [];
  }
  const tags: DockEntryTag[] = [{ kind: "preset" }];
  if (entry.preset.running) {
    tags.push({ kind: "running" });
  }
  let mode: "dock" | "solo" | "wallpaper" = entry.preset.mode;
  if (entry.preset.running) {
    if (entry.preset.running_place === "embedded") {
      mode = "dock";
    } else if (entry.preset.running_place === "window") {
      mode = "solo";
    } else if (entry.preset.running_place === "wallpaper") {
      mode = "wallpaper";
    }
  }
  tags.push({ kind: "mode", mode });
  return tags;
}
