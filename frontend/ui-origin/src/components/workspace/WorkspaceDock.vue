<script setup lang="ts">
// 工作区主窗左栏顶部 Dock：横向网格图标，折叠后收成纵向图标窄栏，显示运行点与激活态。

import { computed, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { buildDockEntries, buildDockItemsAfterReorder } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { textIconInitial } from "@src/ui/icon";
import { t } from "@src/i18n";

const props = defineProps<{
  plugins: PluginViewModel[];
  presets: PresetView[];
  dock: DockConfig;
  activePluginId: string | null;
  activePresetId: string | null;
  rail?: boolean;
}>();

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  reorder: [items: DockItem[]];
}>();

const draggedKey = ref<string | null>(null);
const failedIcons = ref<{ [key: string]: boolean }>({});

const entries = computed(() =>
  buildDockEntries(props.plugins, props.presets, props.dock.items, props.dock.hidden),
);

function isActive(entry: DockEntry): boolean {
  if (entry.kind === "plugin") {
    return entry.id === props.activePluginId;
  }
  return entry.id === props.activePresetId;
}

function entryInitial(entry: DockEntry): string {
  return textIconInitial(entry.title);
}

function entryIconUrl(entry: DockEntry): string | null {
  if (entry.kind !== "plugin") {
    return null;
  }
  if (failedIcons.value[entry.key] === true) {
    return null;
  }
  return pluginIconUrl(entry.plugin);
}

function entryIsRunning(entry: DockEntry): boolean {
  if (entry.kind === "plugin") {
    return entry.plugin.running;
  }
  return entry.preset.running;
}

function markIconFailed(key: string): void {
  failedIcons.value = { ...failedIcons.value, [key]: true };
}

function selectEntry(entry: DockEntry): void {
  if (entry.kind === "plugin") {
    emit("select-plugin", entry.plugin);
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
  if (sourceKey === null || sourceKey === entry.key) {
    return;
  }
  const fromIndex = entries.value.findIndex((item) => item.key === sourceKey);
  const toIndex = entries.value.findIndex((item) => item.key === entry.key);
  if (fromIndex < 0 || toIndex < 0) {
    return;
  }
  const next = entries.value.slice();
  const moved = next.splice(fromIndex, 1)[0];
  if (moved === undefined) {
    return;
  }
  next.splice(toIndex, 0, moved);
  emit("reorder", buildDockItemsAfterReorder(next, props.dock.items));
}
</script>

<template>
  <div class="cogx-workspace-dock" :class="rail ? 'cogx-workspace-dock--rail' : ''">
    <button
      v-for="entry in entries"
      :key="entry.key"
      type="button"
      draggable="true"
      class="cogx-workspace-dock__item"
      :class="isActive(entry) ? 'cogx-workspace-dock__item--active' : ''"
      :title="entry.title"
      :aria-label="entry.title"
      :data-dock-key="entry.key"
      @click="selectEntry(entry)"
      @dragstart="onDragStart(entry, $event)"
      @dragover.prevent
      @drop="onDrop(entry, $event)"
    >
      <img
        v-if="entryIconUrl(entry) !== null"
        :src="entryIconUrl(entry) ?? undefined"
        :alt="entry.title"
        class="size-9 rounded-md object-cover"
        @error="markIconFailed(entry.key)"
      />
      <span v-else class="text-sm font-medium text-muted-foreground">
        {{ entryInitial(entry) }}
      </span>
      <span v-if="entryIsRunning(entry)" class="cogx-workspace-dock__dot"></span>
    </button>
    <p v-if="entries.length === 0" class="px-2 py-2 text-center text-xs text-muted-foreground">
      {{ t("dockUi.empty") }}
    </p>
  </div>
</template>
