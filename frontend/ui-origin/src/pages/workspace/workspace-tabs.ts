// 工作区主窗标签模型：标签类型、增删激活、拖动排序与保留判定，全部为纯函数便于单测。

import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { shouldKeepPluginView, shouldKeepPresetView } from "@src/pages/workspace/active-view";

/// 插件标签：对应主窗内嵌 iframe 插件。
export interface PluginTab {
  id: string;
  kind: "plugin";
  pluginId: string;
}

/// 预设标签：对应嵌入主窗的场景预设。
export interface PresetTab {
  id: string;
  kind: "preset";
  presetId: string;
}

/// 文件标签：对应只读文件预览。
export interface FileTab {
  id: string;
  kind: "file";
  path: string;
  title: string;
}

/// 工作区主窗标签联合类型。
export type WorkspaceTab = PluginTab | PresetTab | FileTab;

/// 插件标签标识。
export function pluginTabId(pluginId: string): string {
  return `plugin:${pluginId}`;
}

/// 预设标签标识。
export function presetTabId(presetId: string): string {
  return `preset:${presetId}`;
}

/// 文件标签标识：按工作区相对路径唯一。
export function fileTabId(path: string): string {
  return `file:${path}`;
}

/// 创建插件标签。
export function pluginTab(pluginId: string): PluginTab {
  return { id: pluginTabId(pluginId), kind: "plugin", pluginId };
}

/// 创建预设标签。
export function presetTab(presetId: string): PresetTab {
  return { id: presetTabId(presetId), kind: "preset", presetId };
}

/// 创建文件标签。
export function fileTab(path: string, title: string): FileTab {
  return { id: fileTabId(path), kind: "file", path, title };
}

/// 打开标签：不存在时追加并返回新数组；已存在时返回原数组。
export function openWorkspaceTab(tabs: WorkspaceTab[], tab: WorkspaceTab): WorkspaceTab[] {
  if (tabs.some((item) => item.id === tab.id)) {
    return tabs;
  }
  return [...tabs, tab];
}

/// 关闭标签：返回新标签列表与应激活的标签标识；关闭激活标签时优先激活右侧相邻标签。
export function closeWorkspaceTab(
  tabs: WorkspaceTab[],
  activeId: string | null,
  id: string,
): { tabs: WorkspaceTab[]; activeId: string | null } {
  const index = tabs.findIndex((tab) => tab.id === id);
  if (index < 0) {
    return { tabs, activeId };
  }
  const next = tabs.slice();
  next.splice(index, 1);
  if (activeId !== id) {
    return { tabs: next, activeId };
  }
  const neighbor = next[index] ?? next[index - 1] ?? null;
  return { tabs: next, activeId: neighbor?.id ?? null };
}

/// 拖动排序：按给定标识顺序重排，未出现在顺序里的标签按原顺序追加到末尾。
export function reorderWorkspaceTabs(tabs: WorkspaceTab[], orderedIds: string[]): WorkspaceTab[] {
  const ordered: WorkspaceTab[] = [];
  for (const id of orderedIds) {
    const tab = tabs.find((item) => item.id === id);
    if (tab !== undefined) {
      ordered.push(tab);
    }
  }
  for (const tab of tabs) {
    if (!ordered.includes(tab)) {
      ordered.push(tab);
    }
  }
  return ordered;
}

/// 按保留判定过滤插件与预设标签，文件标签始终保留；返回保留下来的标签与被移除的插件标识。
export function reconcileWorkspaceTabs(
  tabs: WorkspaceTab[],
  keepPlugin: (pluginId: string) => boolean,
  keepPreset: (presetId: string) => boolean,
): { tabs: WorkspaceTab[]; removedPluginIds: string[] } {
  const kept: WorkspaceTab[] = [];
  const removedPluginIds: string[] = [];
  for (const tab of tabs) {
    if (tab.kind === "plugin") {
      if (keepPlugin(tab.pluginId)) {
        kept.push(tab);
      } else {
        removedPluginIds.push(tab.pluginId);
      }
      continue;
    }
    if (tab.kind === "preset") {
      if (keepPreset(tab.presetId)) {
        kept.push(tab);
      }
      continue;
    }
    kept.push(tab);
  }
  return { tabs: kept, removedPluginIds };
}

/// 首次载入时的初始标签：运行中的嵌入预设在前，其次是运行中的 Dock 插件。
export function initialWorkspaceTabs(
  presets: PresetView[],
  plugins: PluginViewModel[],
): WorkspaceTab[] {
  const initial: WorkspaceTab[] = [];
  for (const preset of presets) {
    if (shouldKeepPresetView(preset)) {
      initial.push(presetTab(preset.preset_id));
    }
  }
  for (const plugin of plugins) {
    if (shouldKeepPluginView(plugin)) {
      initial.push(pluginTab(plugin.plugin_id));
    }
  }
  return initial;
}
