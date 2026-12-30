<script setup lang="ts">
// 独立插件坞窗口专属玻璃卡片网格：按分类标签分组折叠，大图标、名称与状态标签，支持拖拽排序与右键启动/关闭。

import { computed, ref } from "vue";
import { PhCaretDown } from "@phosphor-icons/vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { t } from "@src/i18n";
import { Button } from "@src/components/ui/button";
import {
  buildDockEntries,
  buildDockItemsAfterReorder,
  groupDockEntries,
  isDockCategoryCollapsed,
  reorderDockEntries,
  sameDockCategory,
} from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import DockCard from "@src/components/DockCard.vue";
import DockContextMenu from "@src/components/DockContextMenu.vue";
import DockPresetContextMenu from "@src/components/DockPresetContextMenu.vue";
import { ContextMenu, ContextMenuTrigger } from "@src/components/ui/context-menu";

const props = defineProps<{
  plugins: PluginViewModel[];
  presets: PresetView[];
  launchers: LauncherView[];
  dock: DockConfig;
  ready?: boolean;
}>();

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  "select-launcher": [launcher: LauncherView];
  reorder: [items: DockItem[]];
  "toggle-category": [categoryId: string, collapsed: boolean];
  "open-plugin-detail": [plugin: PluginViewModel];
  "run-plugin-mode": [plugin: PluginViewModel, mode: "dock" | "solo" | "wallpaper"];
  "stop-plugin": [plugin: PluginViewModel];
  "open-preset-detail": [preset: PresetView];
  "run-preset-mode": [preset: PresetView, mode: "dock" | "solo" | "wallpaper"];
  "stop-preset": [preset: PresetView];
  discover: [];
}>();

const draggedKey = ref<string | null>(null);
const entries = computed(() =>
  buildDockEntries(
    props.plugins,
    props.presets,
    props.launchers,
    props.dock.items,
    props.dock.hidden,
  ),
);
const groups = computed(() => groupDockEntries(entries.value, props.dock));

// 分类标签文案：默认分类走翻译，自定义分类取用户填写的名称。
function categoryLabel(categoryId: string): string {
  switch (categoryId) {
    case "plugin":
      return t("dockUi.categoryPlugin");
    case "weblet":
      return t("dockUi.categoryWeblet");
    case "preset":
      return t("dockUi.categoryPreset");
    case "launcher":
      return t("dockUi.categoryLauncher");
    default: {
      const found = props.dock.categories.find((category) => category.category_id === categoryId);
      return found?.name ?? categoryId;
    }
  }
}

function isCategoryCollapsed(categoryId: string): boolean {
  return isDockCategoryCollapsed(props.dock, categoryId);
}

function toggleCategory(categoryId: string): void {
  emit("toggle-category", categoryId, !isCategoryCollapsed(categoryId));
}

// 取插件当前承载的分屏预设名称，用于卡片状态标签。
function presetNameFor(entry: DockEntry): string | null {
  if (entry.kind !== "plugin") {
    return null;
  }
  const presetId = entry.plugin.running_preset_id;
  if (presetId === null) {
    return null;
  }
  const preset = props.presets.find((item) => item.preset_id === presetId);
  return preset?.name ?? presetId;
}

function selectEntry(entry: DockEntry): void {
  if (entry.kind === "plugin") {
    if (entry.plugin.running_mode === "wallpaper") {
      return;
    }
    emit("select-plugin", entry.plugin);
    return;
  }
  if (entry.kind === "preset") {
    if (entry.preset.running_place === "wallpaper") {
      return;
    }
    emit("select-preset", entry.preset);
    return;
  }
  emit("select-launcher", entry.launcher);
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
  if (source === undefined || !sameDockCategory(props.dock, source, entry)) {
    return;
  }
  const next = reorderDockEntries(entries.value, sourceKey, entry.key);
  if (next === null) {
    return;
  }
  emit("reorder", buildDockItemsAfterReorder(next, props.dock.items));
}
</script>

<template>
  <div
    class="cogx-dock-window-grid h-full w-full overflow-x-hidden overflow-y-auto px-3 py-3"
    data-cogx-dock-grid
  >
    <div
      v-for="group in groups"
      :key="group.categoryId"
      class="cogx-dock-window-grid__group"
      :data-dock-category="group.categoryId"
    >
      <button
        type="button"
        class="cogx-dock-window-grid__group-header"
        :aria-expanded="!isCategoryCollapsed(group.categoryId)"
        :title="categoryLabel(group.categoryId)"
        @click="toggleCategory(group.categoryId)"
      >
        <PhCaretDown
          class="cogx-dock-window-grid__group-caret size-3.5 shrink-0 transition-transform"
          :class="{ '-rotate-90': isCategoryCollapsed(group.categoryId) }"
          aria-hidden="true"
        />
        <span class="cogx-dock-window-grid__group-title truncate">{{
          categoryLabel(group.categoryId)
        }}</span>
        <span class="cogx-dock-window-grid__group-count">{{ group.entries.length }}</span>
      </button>
      <div
        v-show="!isCategoryCollapsed(group.categoryId)"
        class="cogx-dock-window-grid__group-entries"
      >
        <template v-for="entry in group.entries" :key="`${group.categoryId}:${entry.key}`">
          <ContextMenu v-if="entry.kind === 'plugin'">
            <ContextMenuTrigger as-child>
              <DockCard
                :entry="entry"
                :active="false"
                :running="entry.plugin.running"
                :preset-name="presetNameFor(entry)"
                @select="selectEntry(entry)"
                @drag-start="onDragStart(entry, $event)"
                @drop="onDrop(entry, $event)"
              />
            </ContextMenuTrigger>
            <DockContextMenu
              :plugin="entry.plugin"
              @detail="emit('open-plugin-detail', entry.plugin)"
              @run-mode="(mode) => emit('run-plugin-mode', entry.plugin, mode)"
              @stop-plugin="emit('stop-plugin', entry.plugin)"
            />
          </ContextMenu>
          <ContextMenu v-else-if="entry.kind === 'preset'">
            <ContextMenuTrigger as-child>
              <DockCard
                :entry="entry"
                :active="false"
                :running="entry.preset.running"
                @select="selectEntry(entry)"
                @drag-start="onDragStart(entry, $event)"
                @drop="onDrop(entry, $event)"
              />
            </ContextMenuTrigger>
            <DockPresetContextMenu
              :preset="entry.preset"
              @detail="emit('open-preset-detail', entry.preset)"
              @run-mode="(mode) => emit('run-preset-mode', entry.preset, mode)"
              @stop-preset="emit('stop-preset', entry.preset)"
            />
          </ContextMenu>
          <DockCard
            v-else
            :entry="entry"
            :active="false"
            :running="false"
            @select="selectEntry(entry)"
            @drag-start="onDragStart(entry, $event)"
            @drop="onDrop(entry, $event)"
          />
        </template>
      </div>
    </div>
    <Button
      v-if="props.ready !== false && entries.length === 0"
      variant="outline"
      size="sm"
      bem="cogx-dock-window-grid__discover-button"
      class="cogx-dock-window-grid__discover"
      @click="emit('discover')"
    >
      {{ t("dockUi.discover") }}
    </Button>
  </div>
</template>
