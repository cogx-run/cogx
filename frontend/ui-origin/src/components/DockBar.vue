<script setup lang="ts">
// 共享程序坞栏：主窗内嵌与独立 dock 窗口共用，支持图标、运行态、激活态与拖拽排序。

import { computed, nextTick, onMounted, onUpdated, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { buildDockEntries, buildDockItemsAfterReorder } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { textIconInitial } from "@src/ui/icon";
import { t } from "@src/i18n";
import { Button } from "@src/components/ui/button";

const props = withDefaults(
  defineProps<{
    plugins: PluginViewModel[];
    presets: PresetView[];
    dock: DockConfig;
    activePluginId: string | null;
    activePresetId: string | null;
    overflowMore?: boolean;
  }>(),
  { overflowMore: false },
);

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  reorder: [items: DockItem[]];
}>();

const container = ref<HTMLElement | null>(null);
const overflowing = ref(false);
const moreOpen = ref(false);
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

function entryKey(entry: DockEntry): string {
  return entry.kind === "plugin" ? entry.plugin.plugin_id : entry.key;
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
  moreOpen.value = false;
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

function updateOverflow(): void {
  if (!props.overflowMore || container.value === null) {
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
  <div
    ref="container"
    class="flex h-full w-full flex-col items-center gap-2 overflow-y-auto bg-card px-2 py-2"
    :class="props.overflowMore ? '' : 'border-r border-border'"
  >
    <div class="flex flex-1 flex-col items-center gap-2">
      <button
        v-for="entry in entries"
        :key="entry.key"
        type="button"
        draggable="true"
        class="relative flex size-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border transition-colors"
        :class="
          isActive(entry)
            ? 'border-primary bg-card ring-2 ring-ring/30'
            : 'border-border bg-muted/40 hover:border-ring hover:bg-muted'
        "
        :title="entry.title"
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
        <span
          v-if="entryIsRunning(entry)"
          class="absolute bottom-1 right-1 size-2 rounded-full bg-primary ring-2 ring-card"
        ></span>
        <span
          v-if="isActive(entry)"
          class="absolute left-0 top-1/2 h-6 w-0.5 -translate-y-1/2 rounded-r bg-primary"
        ></span>
      </button>
      <p
        v-if="entries.length === 0"
        class="px-2 text-center text-xs leading-snug text-muted-foreground"
      >
        {{ t("dockUi.empty") }}
      </p>
    </div>
    <Button
      v-if="props.overflowMore && overflowing"
      variant="outline"
      size="sm"
      class="w-12 shrink-0 px-0 text-xs"
      @click="moreOpen = !moreOpen"
    >
      {{ t("dockUi.more") }}
    </Button>
    <div
      v-if="moreOpen"
      class="fixed inset-0 z-50 flex items-start justify-end bg-foreground/20 p-2"
      data-dock-more-panel="true"
      @click.self="moreOpen = false"
    >
      <div
        class="flex max-h-full w-60 flex-col gap-2 overflow-y-auto rounded-lg border border-border bg-popover p-3 shadow-lg"
      >
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm font-medium text-popover-foreground">{{
            t("dockUi.allPlugins")
          }}</span>
          <Button variant="outline" size="xs" @click="moreOpen = false">
            {{ t("dockUi.close") }}
          </Button>
        </div>
        <button
          v-for="entry in entries"
          :key="`more-${entry.key}`"
          type="button"
          class="flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-popover-foreground hover:bg-accent hover:text-accent-foreground"
          :title="entry.title"
          @click="selectEntry(entry)"
        >
          <span
            class="flex size-6 shrink-0 items-center justify-center rounded bg-muted text-xs text-muted-foreground"
          >
            {{ entryInitial(entry) }}
          </span>
          <span class="truncate">{{ entry.title }}</span>
        </button>
      </div>
    </div>
  </div>
</template>
