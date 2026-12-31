<script setup lang="ts">
// 独立插件坞窗口：CSS 自绘透明玻璃背景、外圈留白阴影与玻璃标题栏，内容为独立插件坞玻璃卡片网格。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createWorkspaceStore } from "@src/data/workspace-store";
import { t } from "@src/i18n";
import { withDockCategoryCollapsed } from "@src/ui/dock-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  closeWorkspacePlugin,
  closeWorkspacePreset,
  openWorkshop,
  openWorkspacePlugin,
  openWorkspacePreset,
  runWorkspacePluginMode,
  runWorkspacePresetMode,
} from "@src/pages/workspace/workspace-actions";
import DockWindowGrid from "@src/components/DockWindowGrid.vue";
import WindowResizeHandles from "@src/components/WindowResizeHandles.vue";
import { applyThemeLinksEvent } from "@src/theme-links";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import { PhPushPin, PhSquaresFour, PhX } from "@phosphor-icons/vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId, true);
const { plugins, presets, launchers, dock, notice, ready } = store;
const opening = ref(false);
const reordering = ref(false);
const pinned = ref(false);
const workspaceName = ref(props.workspaceId);
const glass = computed(() => dock.value.transparent);
const systemTitlebar = computed(() => dock.value.titlebar);

// 标题栏拖动：调用宿主开始拖动当前窗口。
function startDragging(): void {
  void props.client.api.window.start_dragging().catch((error: unknown) => {
    notice.value = errorMessage(error);
  });
}

// 缩放请求失败时显示提示。
function handleResizeError(message: string): void {
  notice.value = message;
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
  if (plugin.running_mode === "wallpaper") {
    return;
  }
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
  if (preset.running_place === "wallpaper") {
    return;
  }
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

// Dock 右键菜单：打开独立插件详情窗口。
function handleOpenPluginDetail(plugin: PluginViewModel): void {
  void props.client.api.view
    .open_detail({
      workspace_id: props.workspaceId,
      kind: "plugin",
      target_id: plugin.plugin_id,
      title: plugin.title,
    })
    .catch((error: unknown) => {
      notice.value = errorMessage(error);
    });
}

// Dock 右键菜单：以指定模式运行插件；wallpaper 走全局槽位轮转。
async function handleRunPluginMode(
  plugin: PluginViewModel,
  mode: "dock" | "solo" | "wallpaper",
): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await runWorkspacePluginMode(props.client.api, props.workspaceId, plugin, mode);
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

// Dock 右键菜单：停止正在运行的插件实例。
async function handleStopPlugin(plugin: PluginViewModel): Promise<void> {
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

// Dock 右键菜单：打开独立分屏预设详情窗口。
function handleOpenPresetDetail(preset: PresetView): void {
  void props.client.api.view
    .open_detail({
      workspace_id: props.workspaceId,
      kind: "preset",
      target_id: preset.preset_id,
      title: preset.name,
    })
    .catch((error: unknown) => {
      notice.value = errorMessage(error);
    });
}

// Dock 右键菜单：以指定模式运行分屏预设。
async function handleRunPresetMode(
  preset: PresetView,
  mode: "dock" | "solo" | "wallpaper",
): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await runWorkspacePresetMode(props.client.api, props.workspaceId, preset, mode);
    await Promise.all([store.refreshPresets(), store.refreshPlugins()]);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

// Dock 右键菜单：停止分屏预设及其槽位实例。
async function handleStopPreset(preset: PresetView): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await closeWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
    await Promise.all([store.refreshPresets(), store.refreshPlugins()]);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

// 插件坞空态按钮：跳转到 CogX 工坊首页。
async function handleDiscover(): Promise<void> {
  try {
    notice.value = null;
    await openWorkshop(props.client.api);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 点击程序启动器：直接启动对应软件。
async function selectLauncher(launcher: LauncherView): Promise<void> {
  notice.value = null;
  try {
    await props.client.api.launcher.launch({ launcher_id: launcher.launcher_id });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 切换分类折叠状态并落盘，与主窗插件坞保持同步。
async function toggleCategory(categoryId: string, collapsed: boolean): Promise<void> {
  const next = withDockCategoryCollapsed(dock.value, categoryId, collapsed);
  try {
    const result = await props.client.api.dock.save({
      workspace_id: props.workspaceId,
      dock: next,
    });
    dock.value = result.dock;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function saveOrder(items: DockItem[]): Promise<void> {
  if (reordering.value) {
    return;
  }
  reordering.value = true;
  try {
    const result = await props.client.api.dock.save({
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
  props.client.onPush("language.changed", () => {
    notice.value = null;
  }),
  props.client.onPush("theme.links_changed", (data) => {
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
  <div class="cogx-dock-window-app" data-cogx-dock-window>
    <WindowResizeHandles v-if="!systemTitlebar" :client="client" @error="handleResizeError" />
    <div
      class="cogx-dock-window-app__shell"
      data-cogx-dock-shell
      :data-cogx-glass="glass ? 'true' : 'false'"
      :class="{
        'cogx-dock-window-app__shell--opaque': !glass,
        'cogx-dock-window-app__shell--native-titlebar': systemTitlebar,
      }"
    >
      <div
        v-if="!systemTitlebar"
        class="cogx-dock-window-app__titlebar"
        data-cogx-dock-titlebar
        data-dock-titlebar="true"
        @pointerdown="startDragging"
      >
        <span
          class="cogx-dock-window-app__titlebar-title flex min-w-0 items-center gap-1.5 text-xs font-medium text-foreground"
        >
          <PhSquaresFour class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="cogx-dock-window-app__titlebar-text truncate">{{
            t("dockUi.windowTitle", { name: workspaceName })
          }}</span>
        </span>
        <span class="cogx-dock-window-app__titlebar-actions flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="cogx-dock-window-app__titlebar-button cogx-dock-window-app__pin-button"
            data-cogx-dock-pin
            :class="{ 'cogx-dock-window-app__titlebar-button--pinned': pinned }"
            :title="pinned ? t('dockUi.unpin') : t('dockUi.pin')"
            :aria-label="pinned ? t('dockUi.unpin') : t('dockUi.pin')"
            @pointerdown.stop
            @click.stop="togglePinned"
          >
            <PhPushPin class="size-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            class="cogx-dock-window-app__titlebar-button cogx-dock-window-app__close-button"
            data-cogx-dock-close
            :title="t('dockUi.closeWindow')"
            :aria-label="t('dockUi.closeWindow')"
            @pointerdown.stop
            @click.stop="closeWindow"
          >
            <PhX class="size-3.5" aria-hidden="true" />
          </button>
        </span>
      </div>
      <div
        class="cogx-dock-window-app__content relative min-h-0 flex-1 overflow-hidden"
        data-cogx-dock-content
      >
        <DockWindowGrid
          :plugins="plugins"
          :presets="presets"
          :launchers="launchers"
          :dock="dock"
          :ready="ready"
          @select-plugin="selectPlugin"
          @select-preset="selectPreset"
          @select-launcher="selectLauncher"
          @toggle-category="toggleCategory"
          @reorder="saveOrder"
          @open-plugin-detail="handleOpenPluginDetail"
          @run-plugin-mode="handleRunPluginMode"
          @stop-plugin="handleStopPlugin"
          @open-preset-detail="handleOpenPresetDetail"
          @run-preset-mode="handleRunPresetMode"
          @stop-preset="handleStopPreset"
          @discover="handleDiscover"
        />
        <Alert
          v-if="notice !== null"
          variant="destructive"
          class="cogx-dock-window-app__toast absolute bottom-3 right-3 z-50 w-auto max-w-xs rounded-md px-2 py-1"
        >
          <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
        </Alert>
      </div>
    </div>
  </div>
</template>
