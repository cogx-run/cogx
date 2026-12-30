<script setup lang="ts">
// 工作区侧栏插件坞图标区：主窗侧栏网格与窄栏纵向栏共用同一套图标、拖拽与右键菜单逻辑。

import { computed, nextTick, onMounted, onUpdated, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  buildDockEntries,
  buildDockItemsAfterReorder,
  dockEntryIconUrl,
  dockEntryIsActive,
  dockEntryIsRunning,
  reorderDockEntries,
} from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { t } from "@src/i18n";
import DockContextMenu from "@src/components/DockContextMenu.vue";
import DockPresetContextMenu from "@src/components/DockPresetContextMenu.vue";
import DockEntryButton from "@src/components/DockEntryButton.vue";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import { Button } from "@src/components/ui/button";
import { ContextMenu, ContextMenuTrigger } from "@src/components/ui/context-menu";

const props = withDefaults(
  defineProps<{
    plugins: PluginViewModel[];
    presets: PresetView[];
    dock: DockConfig;
    activePluginId: string | null;
    activePresetId: string | null;
    layout?: "column" | "grid";
    overflowMore?: boolean;
    ready?: boolean;
  }>(),
  { layout: "column", overflowMore: false, ready: true },
);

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

const container = ref<HTMLElement | null>(null);
const overflowing = ref(false);
const moreOpen = ref(false);
const draggedKey = ref<string | null>(null);

const isColumn = computed(() => props.layout === "column");

const containerClass = computed(() => {
  if (isColumn.value) {
    return [
      "flex h-full w-full flex-col items-center gap-2 overflow-y-auto bg-card px-2 py-2",
      props.overflowMore ? "" : "border-r border-border",
    ];
  }
  return ["cogx-workspace-dock"];
});

const entries = computed(() =>
  buildDockEntries(props.plugins, props.presets, props.dock.items, props.dock.hidden),
);

function isActive(entry: DockEntry): boolean {
  return dockEntryIsActive(entry, props.activePluginId, props.activePresetId);
}

function entryIsRunning(entry: DockEntry): boolean {
  return dockEntryIsRunning(entry);
}

function selectEntry(entry: DockEntry): void {
  moreOpen.value = false;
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

// 窄栏插件坞内容超出高度时显示“更多”入口。
function updateOverflow(): void {
  if (!props.overflowMore || !isColumn.value || container.value === null) {
    overflowing.value = false;
    return;
  }
  const element = container.value;
  overflowing.value = element.clientHeight > 0 && element.scrollHeight > element.clientHeight + 1;
}

onMounted(() => {
  void nextTick(updateOverflow);
});

onUpdated(() => {
  void nextTick(updateOverflow);
});
</script>

<template>
  <div ref="container" class="cogx-dock-bar" :class="containerClass">
    <div
      class="cogx-dock-bar__entries"
      :class="isColumn ? 'flex flex-1 flex-col items-center gap-2' : 'contents'"
    >
      <template v-for="entry in entries" :key="entry.key">
        <ContextMenu v-if="entry.kind === 'plugin'">
          <ContextMenuTrigger as-child>
            <DockEntryButton
              :entry="entry"
              :column="isColumn"
              :active="isActive(entry)"
              :running="entryIsRunning(entry)"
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
            <DockEntryButton
              :entry="entry"
              :column="isColumn"
              :active="isActive(entry)"
              :running="entryIsRunning(entry)"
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
        v-if="props.ready && entries.length === 0"
        variant="outline"
        size="sm"
        bem="cogx-dock-bar__discover-button"
        class="shrink-0"
        @click="emit('discover')"
      >
        {{ t("dockUi.discover") }}
      </Button>
    </div>
    <Button
      v-if="isColumn && overflowMore && overflowing"
      variant="outline"
      size="sm"
      bem="cogx-dock-bar__more-button"
      class="w-12 shrink-0 px-0 text-xs"
      @click="moreOpen = !moreOpen"
    >
      {{ t("dockUi.more") }}
    </Button>
    <div
      v-if="isColumn && moreOpen"
      class="cogx-dock-bar__more-panel fixed inset-0 z-50 flex items-start justify-end bg-foreground/20 p-2"
      data-dock-more-panel="true"
      @click.self="moreOpen = false"
    >
      <div
        class="cogx-dock-bar__more-content flex max-h-full w-60 flex-col gap-2 overflow-y-auto rounded-lg border border-border bg-popover p-3 shadow-lg"
      >
        <div class="cogx-dock-bar__more-header flex items-center justify-between gap-2">
          <span class="cogx-dock-bar__more-title text-sm font-medium text-popover-foreground">{{
            t("dockUi.allPlugins")
          }}</span>
          <Button
            variant="outline"
            size="xs"
            bem="cogx-dock-bar__more-close-button"
            @click="moreOpen = false"
          >
            {{ t("dockUi.close") }}
          </Button>
        </div>
        <button
          v-for="entry in entries"
          :key="`more-${entry.key}`"
          type="button"
          class="cogx-dock-bar__more-item cogx-hover cogx-hover--subtle flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-popover-foreground"
          :title="entry.title"
          @click="selectEntry(entry)"
        >
          <PluginAvatar
            :icon-url="dockEntryIconUrl(entry)"
            :title="entry.title"
            :seed="entry.id"
            size="xs"
          />
          <span class="cogx-dock-bar__more-item-title truncate">{{ entry.title }}</span>
        </button>
      </div>
    </div>
  </div>
</template>
