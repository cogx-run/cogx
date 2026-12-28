<script setup lang="ts">
// 独立插件坞窗口：CSS 自绘透明玻璃背景、外圈留白阴影与玻璃标题栏，内容为独立插件坞玻璃卡片网格。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { WindowStartResizeDraggingParams } from "@cogx/shared/types/WindowStartResizeDraggingParams";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createWorkspaceStore } from "@src/data/workspace-store";
import { t } from "@src/i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  closeWorkspacePlugin,
  openPluginSettings,
  openWorkspacePlugin,
  openWorkspacePreset,
  restartPluginInMode,
} from "@src/pages/workspace/workspace-actions";
import DockWindowGrid from "@src/components/DockWindowGrid.vue";
import { applyThemeLinksEvent } from "@src/theme-links";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import { PhPushPin, PhSquaresFour, PhX } from "@phosphor-icons/vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId, true);
const { plugins, presets, dock, notice } = store;
const opening = ref(false);
const reordering = ref(false);
const pinned = ref(false);
const workspaceName = ref(props.workspaceId);
const glass = computed(() => dock.value.transparent);
const systemTitlebar = computed(() => dock.value.titlebar);

type ResizeDirection = WindowStartResizeDraggingParams["direction"];

// 自绘窗口的八方向缩放热区：无边框透明窗口没有系统可拖拽边缘，统一由页面发起缩放。
const resizeHandles: Array<{ direction: ResizeDirection; className: string }> = [
  { direction: "north", className: "dock-resize-n" },
  { direction: "south", className: "dock-resize-s" },
  { direction: "east", className: "dock-resize-e" },
  { direction: "west", className: "dock-resize-w" },
  { direction: "north_east", className: "dock-resize-ne" },
  { direction: "north_west", className: "dock-resize-nw" },
  { direction: "south_east", className: "dock-resize-se" },
  { direction: "south_west", className: "dock-resize-sw" },
];

// 标题栏拖动：调用宿主开始拖动当前窗口。
function startDragging(): void {
  void props.client.api.window.start_dragging().catch((error: unknown) => {
    notice.value = errorMessage(error);
  });
}

// 边缘缩放：把方向交给宿主调用窗口层 start_resize_dragging。
function startResize(direction: ResizeDirection): void {
  void props.client.api.window.start_resize_dragging({ direction }).catch((error: unknown) => {
    notice.value = errorMessage(error);
  });
}

// 置顶按钮：切换当前 Dock 窗口的置顶状态。
async function togglePinned(): Promise<void> {
  const next = !pinned.value;
  try {
    await props.client.api.window.set_always_on_top({ always_on_top: next });
    pinned.value = next;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 关闭窗口：销毁后宿主自动恢复主窗内嵌形态。
async function closeWindow(): Promise<void> {
  try {
    await props.client.api.window.close();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function selectPlugin(plugin: PluginViewModel): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await openWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
  } catch {
    // 唤醒失败由宿主通知窗反馈。
  } finally {
    opening.value = false;
  }
}

async function selectPreset(preset: PresetView): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await openWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

// Dock 右键菜单：打开控制中心该工作区插件管理页并高亮插件。
function handleOpenPluginSettings(plugin: PluginViewModel): void {
  void openPluginSettings(props.client.api, props.workspaceId, plugin.plugin_id).catch(
    (error: unknown) => {
      notice.value = errorMessage(error);
    },
  );
}

// Dock 右键菜单：启动插件（默认形态或指定形态）。
async function handleStartPlugin(
  plugin: PluginViewModel,
  mode: "default" | "solo" | "dock",
): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    if (mode === "default") {
      await openWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
    } else {
      await restartPluginInMode(props.client.api, props.workspaceId, plugin, mode);
    }
    await store.refreshPlugins();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

// Dock 右键菜单：关闭正在运行的插件实例。
async function handleClosePlugin(plugin: PluginViewModel): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await closeWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

// Dock 右键菜单：以指定形态启动或重启插件。
async function handleRestartPlugin(plugin: PluginViewModel, mode: "solo" | "dock"): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await restartPluginInMode(props.client.api, props.workspaceId, plugin, mode);
    await store.refreshPlugins();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

async function saveOrder(items: DockItem[]): Promise<void> {
  if (reordering.value) {
    return;
  }
  reordering.value = true;
  try {
    const result = await props.client.api.dock.set({
      workspace_id: props.workspaceId,
      dock: { ...dock.value, items },
    });
    dock.value = result.dock;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    reordering.value = false;
  }
}

const eventDisposers = [
  store.events.subscribe("language-changed", () => {
    notice.value = null;
  }),
  store.events.subscribe("theme-links", (_event, data) => {
    applyThemeLinksEvent(data);
  }),
];

onMounted(() => {
  void props.client.api.workspace
    .list({ page_size: 200 })
    .then((result) => {
      const found = result.workspaces.find((item) => item.workspace_id === props.workspaceId);
      if (found !== undefined) {
        workspaceName.value = found.name;
      }
    })
    .catch(() => {});
});

onBeforeUnmount(() => {
  for (const dispose of eventDisposers) {
    dispose();
  }
  store.dispose();
});
</script>

<template>
  <div class="dock-window-root" :class="{ 'dock-window-root--framed': !systemTitlebar }">
    <template v-if="!systemTitlebar">
      <div
        v-for="handle in resizeHandles"
        :key="handle.direction"
        class="dock-resize-handle"
        :class="handle.className"
        @pointerdown.prevent.stop="startResize(handle.direction)"
      />
    </template>
    <div
      class="dock-window-shell"
      :class="{
        'dock-window-shell--opaque': !glass,
        'dock-window-shell--native-titlebar': systemTitlebar,
      }"
    >
      <div
        v-if="!systemTitlebar"
        class="dock-titlebar"
        data-dock-titlebar="true"
        @pointerdown="startDragging"
      >
        <span class="flex min-w-0 items-center gap-1.5 text-xs font-medium text-foreground">
          <PhSquaresFour class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="truncate">{{ t("dockUi.windowTitle", { name: workspaceName }) }}</span>
        </span>
        <span class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="dock-titlebar-btn"
            :class="{ 'dock-titlebar-btn--pinned': pinned }"
            :title="pinned ? t('dockUi.unpin') : t('dockUi.pin')"
            :aria-label="pinned ? t('dockUi.unpin') : t('dockUi.pin')"
            @pointerdown.stop
            @click.stop="togglePinned"
          >
            <PhPushPin class="size-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            class="dock-titlebar-btn"
            :title="t('dockUi.closeWindow')"
            :aria-label="t('dockUi.closeWindow')"
            @pointerdown.stop
            @click.stop="closeWindow"
          >
            <PhX class="size-3.5" aria-hidden="true" />
          </button>
        </span>
      </div>
      <div class="relative min-h-0 flex-1 overflow-hidden">
        <DockWindowGrid
          :plugins="plugins"
          :presets="presets"
          :dock="dock"
          @select-plugin="selectPlugin"
          @select-preset="selectPreset"
          @reorder="saveOrder"
          @open-settings="handleOpenPluginSettings"
          @start-plugin="handleStartPlugin"
          @close-plugin="handleClosePlugin"
          @restart-plugin="handleRestartPlugin"
        />
        <Alert
          v-if="notice !== null"
          variant="destructive"
          class="absolute bottom-2 left-2 right-2 z-50 w-auto rounded-md px-2 py-1"
        >
          <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
        </Alert>
      </div>
    </div>
  </div>
</template>

<style scoped>
.dock-window-root {
  position: relative;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  background: transparent;
}

.dock-window-root--framed {
  padding: 18px;
}

.dock-resize-handle {
  position: absolute;
  z-index: 30;
}

.dock-resize-n {
  top: 0;
  left: 12px;
  right: 12px;
  height: 6px;
  cursor: ns-resize;
}

.dock-resize-s {
  bottom: 0;
  left: 12px;
  right: 12px;
  height: 6px;
  cursor: ns-resize;
}

.dock-resize-e {
  top: 12px;
  right: 0;
  bottom: 12px;
  width: 6px;
  cursor: ew-resize;
}

.dock-resize-w {
  top: 12px;
  left: 0;
  bottom: 12px;
  width: 6px;
  cursor: ew-resize;
}

.dock-resize-ne {
  top: 0;
  right: 0;
  width: 12px;
  height: 12px;
  cursor: nesw-resize;
}

.dock-resize-nw {
  top: 0;
  left: 0;
  width: 12px;
  height: 12px;
  cursor: nwse-resize;
}

.dock-resize-se {
  right: 0;
  bottom: 0;
  width: 12px;
  height: 12px;
  cursor: nwse-resize;
}

.dock-resize-sw {
  bottom: 0;
  left: 0;
  width: 12px;
  height: 12px;
  cursor: nesw-resize;
}

.dock-window-shell {
  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  overflow: hidden;
  border-radius: 18px;
  border: 1px solid color-mix(in srgb, #ffffff 24%, transparent);
  background-color: color-mix(in srgb, var(--background) 30%, transparent);
  background-image: linear-gradient(
    145deg,
    color-mix(in srgb, #ffffff 16%, transparent),
    transparent 42%,
    color-mix(in srgb, var(--foreground) 4%, transparent)
  );
  box-shadow:
    0 5px 14px rgba(0, 0, 0, 0.3),
    0 1px 3px rgba(0, 0, 0, 0.22),
    inset 0 1px 0 rgba(255, 255, 255, 0.42),
    inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(30px) saturate(165%);
  -webkit-backdrop-filter: blur(30px) saturate(165%);
  color: var(--foreground);
}

.dock-window-shell--opaque {
  background-color: var(--background);
  background-image: none;
}

.dock-window-shell--native-titlebar {
  border-radius: 0;
  border: 0;
  box-shadow: none;
}

.dock-titlebar {
  display: flex;
  flex: 0 0 auto;
  height: 2.25rem;
  cursor: move;
  user-select: none;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0 0.65rem;
  border-bottom: 1px solid color-mix(in srgb, #ffffff 16%, transparent);
  background-color: color-mix(in srgb, var(--background) 14%, transparent);
  background-image: linear-gradient(
    180deg,
    color-mix(in srgb, #ffffff 14%, transparent),
    transparent
  );
  backdrop-filter: blur(18px) saturate(140%);
  -webkit-backdrop-filter: blur(18px) saturate(140%);
}

.dock-titlebar-btn {
  display: flex;
  width: 1.5rem;
  height: 1.5rem;
  align-items: center;
  justify-content: center;
  border-radius: 0.375rem;
  border: 0;
  background: transparent;
  color: var(--muted-foreground);
  cursor: pointer;
  transition:
    background-color 140ms ease,
    color 140ms ease;
}

.dock-titlebar-btn:hover {
  background-color: color-mix(in srgb, var(--foreground) 10%, transparent);
  color: var(--foreground);
}

.dock-titlebar-btn--pinned {
  background-color: color-mix(in srgb, var(--primary) 18%, transparent);
  color: var(--primary);
}
</style>
