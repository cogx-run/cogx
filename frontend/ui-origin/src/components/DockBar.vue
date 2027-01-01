<script setup lang="ts">
// 工作区插件坞图标区：顶部分类标签横向排列，点击切换下方图标列表；主窗侧栏与窄栏浮层共用。

import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { dockEntryIsActive, dockEntryIsRunning } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { useDockInteractions } from "@src/ui/use-dock-interactions";
import { t } from "@src/i18n";
import DockContextMenu from "@src/components/DockContextMenu.vue";
import DockPresetContextMenu from "@src/components/DockPresetContextMenu.vue";
import DockEntryButton from "@src/components/DockEntryButton.vue";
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
    ready?: boolean;
  }>(),
  { ready: true },
);

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  "select-launcher": [launcher: LauncherView];
  reorder: [items: DockItem[]];
  "open-plugin-detail": [plugin: PluginViewModel];
  "run-plugin-mode": [plugin: PluginViewModel, mode: "dock" | "solo" | "wallpaper"];
  "stop-plugin": [plugin: PluginViewModel];
  "open-preset-detail": [preset: PresetView];
  "run-preset-mode": [preset: PresetView, mode: "dock" | "solo" | "wallpaper"];
  "stop-preset": [preset: PresetView];
  discover: [];
}>();

// 非空分类标签、当前选中分类与拖拽排序复用插件坞公共交互；窄栏浮层选择前先收起浮层。
const {
  entries,
  groups,
  activeEntries,
  categoryLabel,
  isActiveCategory,
  selectCategory,
  selectEntry,
  onDragStart,
  onDrop,
} = useDockInteractions({
  plugins: () => props.plugins,
  presets: () => props.presets,
  launchers: () => props.launchers,
  dock: () => props.dock,
  selectPlugin: (plugin) => emit("select-plugin", plugin),
  selectPreset: (preset) => emit("select-preset", preset),
  selectLauncher: (launcher) => emit("select-launcher", launcher),
  reorder: (items) => emit("reorder", items),
});

function isActive(entry: DockEntry): boolean {
  return dockEntryIsActive(entry, props.activePluginId, props.activePresetId);
}

function entryIsRunning(entry: DockEntry): boolean {
  return dockEntryIsRunning(entry);
}
</script>

<template>
  <div class="cogx-dock-bar">
    <div
      v-if="groups.length > 0"
      class="cogx-dock-bar__tabs"
      role="tablist"
      :aria-label="t('dockUi.categoryTabs')"
    >
      <button
        v-for="group in groups"
        :key="group.categoryId"
        type="button"
        role="tab"
        class="cogx-dock-bar__tab"
        :class="{ 'cogx-dock-bar__tab--active': isActiveCategory(group.categoryId) }"
        :aria-selected="isActiveCategory(group.categoryId)"
        :title="categoryLabel(group.categoryId)"
        :data-dock-category="group.categoryId"
        @click="selectCategory(group.categoryId)"
      >
        <span class="cogx-dock-bar__tab-label truncate">{{ categoryLabel(group.categoryId) }}</span>
      </button>
    </div>
    <div v-if="activeEntries.length > 0" class="cogx-workspace-dock" role="tabpanel">
      <template v-for="entry in activeEntries" :key="entry.key">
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
    <Button
      v-if="props.ready && entries.length === 0"
      variant="outline"
      size="sm"
      bem="cogx-dock-bar__discover-button"
      class="cogx-dock-bar__discover-button--compact w-auto max-w-[calc(100%-16px)] self-center border-dashed text-muted-foreground"
      @click="emit('discover')"
    >
      {{ t("dockUi.discover") }}
    </Button>
  </div>
</template>
