<script setup lang="ts">
// 独立插件坞窗口专属玻璃卡片网格：大图标、名称与状态标签，支持拖拽排序与右键启动/关闭。

import { computed, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { t } from "@src/i18n";
import { Button } from "@src/components/ui/button";
import {
  buildDockEntries,
  buildDockItemsAfterReorder,
  reorderDockEntries,
} from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import DockCard from "@src/components/DockCard.vue";
import DockContextMenu from "@src/components/DockContextMenu.vue";
import DockPresetContextMenu from "@src/components/DockPresetContextMenu.vue";
import { ContextMenu, ContextMenuTrigger } from "@src/components/ui/context-menu";

const props = defineProps<{
  plugins: PluginViewModel[];
  presets: PresetView[];
  dock: DockConfig;
  ready?: boolean;
}>();

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  reorder: [items: DockItem[]];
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
  buildDockEntries(props.plugins, props.presets, props.dock.items, props.dock.hidden),
);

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
  if (entry.preset.running_place === "wallpaper") {
    return;
  }
  emit("select-preset", entry.preset);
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
    <template v-for="entry in entries" :key="entry.key">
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
      <ContextMenu v-else>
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
    </template>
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
