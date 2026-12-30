<script setup lang="ts">
// 工作区侧栏插件坞图标区：主窗侧栏与窄栏浮层共用同一套图标、拖拽、分类分组折叠与右键菜单逻辑。

import { computed, nextTick, onMounted, onUpdated, ref } from "vue";
import { PhCaretDown } from "@phosphor-icons/vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  buildDockEntries,
  buildDockItemsAfterReorder,
  dockEntryIconUrl,
  dockEntryIsActive,
  dockEntryIsRunning,
  groupDockEntries,
  isDockCategoryCollapsed,
  reorderDockEntries,
  sameDockCategory,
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
    launchers: LauncherView[];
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
  return ["cogx-dock-bar--grid"];
});

const entries = computed(() =>
  buildDockEntries(
    props.plugins,
    props.presets,
    props.launchers,
    props.dock.items,
    props.dock.hidden,
  ),
);

// 分类分组：按分类标签顺序排列，空分组不显示，隐藏条目不出现在插件坞。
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
    <template v-if="isColumn">
      <div class="cogx-dock-bar__entries flex flex-1 flex-col items-center gap-2">
        <template v-for="entry in entries" :key="entry.key">
          <ContextMenu v-if="entry.kind === 'plugin'">
            <ContextMenuTrigger as-child>
              <DockEntryButton
                :entry="entry"
                :column="true"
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
          <ContextMenu v-else-if="entry.kind === 'preset'">
            <ContextMenuTrigger as-child>
              <DockEntryButton
                :entry="entry"
                :column="true"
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
          <DockEntryButton
            v-else
            :entry="entry"
            :column="true"
            :active="false"
            :running="false"
            @select="selectEntry(entry)"
            @drag-start="onDragStart(entry, $event)"
            @drop="onDrop(entry, $event)"
          />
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
        v-if="overflowMore && overflowing"
        variant="outline"
        size="sm"
        bem="cogx-dock-bar__more-button"
        class="w-12 shrink-0 px-0 text-xs"
        @click="moreOpen = !moreOpen"
      >
        {{ t("dockUi.more") }}
      </Button>
      <div
        v-if="moreOpen"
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
    </template>
    <template v-else>
      <div
        v-for="group in groups"
        :key="group.categoryId"
        class="cogx-dock-bar__group"
        :data-dock-category="group.categoryId"
      >
        <button
          type="button"
          class="cogx-dock-bar__group-header"
          :aria-expanded="!isCategoryCollapsed(group.categoryId)"
          :title="categoryLabel(group.categoryId)"
          @click="toggleCategory(group.categoryId)"
        >
          <PhCaretDown
            class="cogx-dock-bar__group-caret size-3 shrink-0 transition-transform"
            :class="{ '-rotate-90': isCategoryCollapsed(group.categoryId) }"
            aria-hidden="true"
          />
          <span class="cogx-dock-bar__group-title truncate">{{
            categoryLabel(group.categoryId)
          }}</span>
          <span class="cogx-dock-bar__group-count">{{ group.entries.length }}</span>
        </button>
        <div v-show="!isCategoryCollapsed(group.categoryId)" class="cogx-workspace-dock">
          <template v-for="entry in group.entries" :key="`${group.categoryId}:${entry.key}`">
            <ContextMenu v-if="entry.kind === 'plugin'">
              <ContextMenuTrigger as-child>
                <DockEntryButton
                  :entry="entry"
                  :column="false"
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
            <ContextMenu v-else-if="entry.kind === 'preset'">
              <ContextMenuTrigger as-child>
                <DockEntryButton
                  :entry="entry"
                  :column="false"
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
            <DockEntryButton
              v-else
              :entry="entry"
              :column="false"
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
        v-if="props.ready && entries.length === 0"
        variant="outline"
        size="sm"
        bem="cogx-dock-bar__discover-button"
        class="shrink-0"
        @click="emit('discover')"
      >
        {{ t("dockUi.discover") }}
      </Button>
    </template>
  </div>
</template>
