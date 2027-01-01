// 插件坞交互组合式函数：条目构建、非空分类标签切换、条目选择与拖拽排序，主窗侧栏与独立窗口共用。

import { computed, ref } from "vue";
import type { ComputedRef, Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { dockCategoryLabel } from "@src/ui/dock-labels";
import {
  buildDockEntries,
  buildDockItemsAfterReorder,
  groupDockEntries,
  reorderDockEntries,
  resolveActiveDockGroup,
  sameDockCategory,
} from "@src/ui/dock-model";
import type { DockEntry, DockGroup } from "@src/ui/dock-model";

/// 插件坞交互依赖：响应式数据来源与对外事件回调。
export interface DockInteractionOptions {
  plugins: () => PluginViewModel[];
  presets: () => PresetView[];
  launchers: () => LauncherView[];
  dock: () => DockConfig;
  selectPlugin: (plugin: PluginViewModel) => void;
  selectPreset: (preset: PresetView) => void;
  selectLauncher: (launcher: LauncherView) => void;
  reorder: (items: DockItem[]) => void;
  beforeSelect?: () => void;
}

/// 插件坞交互状态与方法。
export interface DockInteractions {
  entries: ComputedRef<DockEntry[]>;
  groups: ComputedRef<DockGroup[]>;
  activeGroup: ComputedRef<DockGroup | null>;
  activeEntries: ComputedRef<DockEntry[]>;
  categoryLabel: (categoryId: string) => string;
  isActiveCategory: (categoryId: string) => boolean;
  selectCategory: (categoryId: string) => void;
  selectEntry: (entry: DockEntry) => void;
  onDragStart: (entry: DockEntry, event: DragEvent) => void;
  onDrop: (entry: DockEntry, event: DragEvent) => void;
}

/// 创建插件坞交互：分类标签选中状态只保存在当前组件实例内，分类为空或消失时自动回退到首个非空分类。
export function useDockInteractions(options: DockInteractionOptions): DockInteractions {
  const draggedKey: Ref<string | null> = ref(null);
  const activeCategoryId: Ref<string | null> = ref(null);
  const entries = computed(() =>
    buildDockEntries(
      options.plugins(),
      options.presets(),
      options.launchers(),
      options.dock().items,
      options.dock().hidden,
    ),
  );
  const groups = computed(() => groupDockEntries(entries.value, options.dock()));
  const activeGroup = computed(() => resolveActiveDockGroup(groups.value, activeCategoryId.value));
  const activeEntries = computed(() => activeGroup.value?.entries ?? []);

  function categoryLabel(categoryId: string): string {
    return dockCategoryLabel(options.dock(), categoryId);
  }

  function isActiveCategory(categoryId: string): boolean {
    return activeGroup.value?.categoryId === categoryId;
  }

  function selectCategory(categoryId: string): void {
    activeCategoryId.value = categoryId;
  }

  function selectEntry(entry: DockEntry): void {
    options.beforeSelect?.();
    if (entry.kind === "plugin") {
      if (entry.plugin.running_mode === "wallpaper") {
        return;
      }
      options.selectPlugin(entry.plugin);
      return;
    }
    if (entry.kind === "preset") {
      if (entry.preset.running_place === "wallpaper") {
        return;
      }
      options.selectPreset(entry.preset);
      return;
    }
    options.selectLauncher(entry.launcher);
  }

  function onDragStart(entry: DockEntry, event: DragEvent): void {
    draggedKey.value = entry.key;
    event.dataTransfer?.setData("text/plain", entry.key);
    if (event.dataTransfer !== null) {
      event.dataTransfer.effectAllowed = "move";
    }
  }

  function onDrop(entry: DockEntry, event: DragEvent): void {
    event.preventDefault();
    const sourceKey = draggedKey.value ?? event.dataTransfer?.getData("text/plain") ?? null;
    draggedKey.value = null;
    if (sourceKey === null) {
      return;
    }
    const source = entries.value.find((item) => item.key === sourceKey);
    if (source === undefined || !sameDockCategory(options.dock(), source, entry)) {
      return;
    }
    const next = reorderDockEntries(entries.value, sourceKey, entry.key);
    if (next === null) {
      return;
    }
    options.reorder(buildDockItemsAfterReorder(next, options.dock().items));
  }

  return {
    entries,
    groups,
    activeGroup,
    activeEntries,
    categoryLabel,
    isActiveCategory,
    selectCategory,
    selectEntry,
    onDragStart,
    onDrop,
  };
}
