<script setup lang="ts">
// 独立插件坞窗口玻璃卡片网格：顶部分类标签横向排列，点击切换下方卡片列表，支持拖拽排序与右键启动/关闭。

import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { Button } from "@src/components/ui/button";
import type { DockEntry } from "@src/ui/dock-model";
import { useDockInteractions } from "@src/ui/use-dock-interactions";
import { t } from "@src/i18n";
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
  "open-plugin-detail": [plugin: PluginViewModel];
  "run-plugin-mode": [plugin: PluginViewModel, mode: "dock" | "solo" | "wallpaper"];
  "stop-plugin": [plugin: PluginViewModel];
  "open-preset-detail": [preset: PresetView];
  "run-preset-mode": [preset: PresetView, mode: "dock" | "solo" | "wallpaper"];
  "stop-preset": [preset: PresetView];
  discover: [];
}>();

// 非空分类标签、当前选中分类与拖拽排序复用插件坞公共交互。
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
</script>

<template>
  <div
    class="cogx-dock-window-grid h-full w-full overflow-x-hidden overflow-y-auto"
    data-cogx-dock-grid
  >
    <div
      v-if="groups.length > 0"
      class="cogx-dock-window-grid__tabs"
      role="tablist"
      :aria-label="t('dockUi.categoryTabs')"
    >
      <button
        v-for="group in groups"
        :key="group.categoryId"
        type="button"
        role="tab"
        class="cogx-dock-window-grid__tab"
        :class="{ 'cogx-dock-window-grid__tab--active': isActiveCategory(group.categoryId) }"
        :aria-selected="isActiveCategory(group.categoryId)"
        :title="categoryLabel(group.categoryId)"
        :data-dock-category="group.categoryId"
        @click="selectCategory(group.categoryId)"
      >
        <span class="cogx-dock-window-grid__tab-label truncate">{{
          categoryLabel(group.categoryId)
        }}</span>
      </button>
    </div>
    <div v-if="activeEntries.length > 0" class="cogx-dock-window-grid__entries" role="tabpanel">
      <template v-for="entry in activeEntries" :key="entry.key">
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
    <Button
      v-if="props.ready !== false && entries.length === 0"
      variant="outline"
      size="sm"
      bem="cogx-dock-window-grid__discover-button"
      class="cogx-dock-window-grid__discover w-auto max-w-full self-center border-dashed text-muted-foreground"
      @click="emit('discover')"
    >
      {{ t("dockUi.discover") }}
    </Button>
  </div>
</template>
