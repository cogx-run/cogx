<script setup lang="ts">
// 插件坞图标区：独立插件坞窗口纵向栏与工作区主窗网格共用同一套图标、拖拽与右键菜单逻辑。

import { computed, nextTick, onMounted, onUpdated, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { PhArrowsClockwise, PhGear, PhPlay } from "@phosphor-icons/vue";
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
import DockEntryButton from "@src/components/DockEntryButton.vue";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import { Button } from "@src/components/ui/button";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@src/components/ui/context-menu";

const props = withDefaults(
  defineProps<{
    plugins: PluginViewModel[];
    presets: PresetView[];
    dock: DockConfig;
    activePluginId: string | null;
    activePresetId: string | null;
    layout?: "column" | "grid" | "cards";
    overflowMore?: boolean;
  }>(),
  { layout: "column", overflowMore: false },
);

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  reorder: [items: DockItem[]];
  "open-settings": [plugin: PluginViewModel];
  "restart-plugin": [plugin: PluginViewModel, mode: "solo" | "dock"];
}>();

const container = ref<HTMLElement | null>(null);
const overflowing = ref(false);
const moreOpen = ref(false);
const draggedKey = ref<string | null>(null);

const isColumn = computed(() => props.layout === "column");
const isCards = computed(() => props.layout === "cards");

const containerClass = computed(() => {
  if (isCards.value) {
    return ["flex h-full w-full flex-col gap-1.5 overflow-y-auto bg-transparent px-2 py-2"];
  }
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
  if (sourceKey === null) {
    return;
  }
  const next = reorderDockEntries(entries.value, sourceKey, entry.key);
  if (next === null) {
    return;
  }
  emit("reorder", buildDockItemsAfterReorder(next, props.dock.items));
}

// 独立插件坞窗口内容超出高度时显示“更多”入口。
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
  <div ref="container" :class="containerClass">
    <!-- 独立 Dock 窗口：长方形卡片展示完整名称，保留拖拽与右键菜单。 -->
    <template v-if="isCards">
      <template v-for="entry in entries" :key="entry.key">
        <ContextMenu v-if="entry.kind === 'plugin'">
          <ContextMenuTrigger as-child>
            <button
              type="button"
              draggable="true"
              class="cogx-hover cogx-hover--subtle flex w-full shrink-0 items-center gap-2 rounded-lg border px-2 py-2 text-left transition-colors"
              :class="[
                isActive(entry) ? 'border-primary/50 bg-primary/10' : 'border-border/60 bg-card/70',
                entryIsRunning(entry) ? 'border-primary/70' : '',
              ]"
              :title="entry.title"
              :data-dock-key="entry.key"
              @click="selectEntry(entry)"
              @dragstart="onDragStart(entry, $event)"
              @dragover.prevent
              @drop="onDrop(entry, $event)"
            >
              <PluginAvatar
                :icon-url="dockEntryIconUrl(entry)"
                :title="entry.title"
                :seed="entry.id"
                size="sm"
              />
              <span
                class="min-w-0 flex-1 whitespace-normal break-words text-xs font-medium leading-snug text-foreground"
              >
                {{ entry.title }}
              </span>
              <span
                v-if="entryIsRunning(entry)"
                class="size-1.5 shrink-0 rounded-full bg-primary"
              ></span>
            </button>
          </ContextMenuTrigger>
          <ContextMenuContent>
            <ContextMenuItem @select="emit('open-settings', entry.plugin)">
              <PhGear class="size-4" />
              <span>{{ t("dockMenu.openSettings") }}</span>
            </ContextMenuItem>
            <ContextMenuSeparator />
            <template v-if="entry.plugin.running">
              <ContextMenuItem
                v-if="entry.plugin.running_mode !== 'solo'"
                @select="emit('restart-plugin', entry.plugin, 'solo')"
              >
                <PhArrowsClockwise class="size-4" />
                <span>{{ t("dockMenu.restartSolo") }}</span>
              </ContextMenuItem>
              <ContextMenuItem
                v-if="!entry.plugin.is_weblet && entry.plugin.running_mode !== 'dock'"
                @select="emit('restart-plugin', entry.plugin, 'dock')"
              >
                <PhArrowsClockwise class="size-4" />
                <span>{{ t("dockMenu.restartDock") }}</span>
              </ContextMenuItem>
            </template>
            <template v-else>
              <ContextMenuItem @select="emit('restart-plugin', entry.plugin, 'solo')">
                <PhPlay class="size-4" />
                <span>{{ t("dockMenu.startSolo") }}</span>
              </ContextMenuItem>
              <ContextMenuItem
                v-if="!entry.plugin.is_weblet"
                @select="emit('restart-plugin', entry.plugin, 'dock')"
              >
                <PhPlay class="size-4" />
                <span>{{ t("dockMenu.startDock") }}</span>
              </ContextMenuItem>
            </template>
          </ContextMenuContent>
        </ContextMenu>
        <button
          v-else
          type="button"
          draggable="true"
          class="cogx-hover cogx-hover--subtle flex w-full shrink-0 items-center gap-2 rounded-lg border border-border/60 bg-card/70 px-2 py-2 text-left"
          :class="isActive(entry) ? 'border-primary/50 bg-primary/10' : ''"
          :title="entry.title"
          :data-dock-key="entry.key"
          @click="selectEntry(entry)"
          @dragstart="onDragStart(entry, $event)"
          @dragover.prevent
          @drop="onDrop(entry, $event)"
        >
          <PluginAvatar
            :icon-url="dockEntryIconUrl(entry)"
            :title="entry.title"
            :seed="entry.id"
            size="sm"
          />
          <span
            class="min-w-0 flex-1 whitespace-normal break-words text-xs font-medium leading-snug text-foreground"
          >
            {{ entry.title }}
          </span>
          <span
            v-if="entryIsRunning(entry)"
            class="size-1.5 shrink-0 rounded-full bg-primary"
          ></span>
        </button>
      </template>
      <p v-if="entries.length === 0" class="px-2 py-2 text-center text-xs text-muted-foreground">
        {{ t("dockUi.empty") }}
      </p>
    </template>
    <div v-else :class="isColumn ? 'flex flex-1 flex-col items-center gap-2' : 'contents'">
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
          <ContextMenuContent>
            <ContextMenuItem @select="emit('open-settings', entry.plugin)">
              <PhGear class="size-4" />
              <span>{{ t("dockMenu.openSettings") }}</span>
            </ContextMenuItem>
            <ContextMenuSeparator />
            <template v-if="entry.plugin.running">
              <ContextMenuItem
                v-if="entry.plugin.running_mode !== 'solo'"
                @select="emit('restart-plugin', entry.plugin, 'solo')"
              >
                <PhArrowsClockwise class="size-4" />
                <span>{{ t("dockMenu.restartSolo") }}</span>
              </ContextMenuItem>
              <ContextMenuItem
                v-if="!entry.plugin.is_weblet && entry.plugin.running_mode !== 'dock'"
                @select="emit('restart-plugin', entry.plugin, 'dock')"
              >
                <PhArrowsClockwise class="size-4" />
                <span>{{ t("dockMenu.restartDock") }}</span>
              </ContextMenuItem>
            </template>
            <template v-else>
              <ContextMenuItem @select="emit('restart-plugin', entry.plugin, 'solo')">
                <PhPlay class="size-4" />
                <span>{{ t("dockMenu.startSolo") }}</span>
              </ContextMenuItem>
              <ContextMenuItem
                v-if="!entry.plugin.is_weblet"
                @select="emit('restart-plugin', entry.plugin, 'dock')"
              >
                <PhPlay class="size-4" />
                <span>{{ t("dockMenu.startDock") }}</span>
              </ContextMenuItem>
            </template>
          </ContextMenuContent>
        </ContextMenu>
        <DockEntryButton
          v-else
          :entry="entry"
          :column="isColumn"
          :active="isActive(entry)"
          :running="entryIsRunning(entry)"
          @select="selectEntry(entry)"
          @drag-start="onDragStart(entry, $event)"
          @drop="onDrop(entry, $event)"
        />
      </template>
      <p v-if="entries.length === 0" class="px-2 py-2 text-center text-xs text-muted-foreground">
        {{ t("dockUi.empty") }}
      </p>
    </div>
    <Button
      v-if="isColumn && overflowMore && overflowing"
      variant="outline"
      size="sm"
      class="w-12 shrink-0 px-0 text-xs"
      @click="moreOpen = !moreOpen"
    >
      {{ t("dockUi.more") }}
    </Button>
    <div
      v-if="isColumn && moreOpen"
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
          class="cogx-hover cogx-hover--subtle flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-popover-foreground"
          :title="entry.title"
          @click="selectEntry(entry)"
        >
          <PluginAvatar
            :icon-url="dockEntryIconUrl(entry)"
            :title="entry.title"
            :seed="entry.id"
            size="xs"
          />
          <span class="truncate">{{ entry.title }}</span>
        </button>
      </div>
    </div>
  </div>
</template>
