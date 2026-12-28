<script setup lang="ts">
// 独立插件坞窗口：毛玻璃半透明背景与自绘标题栏（回到侧边栏、置顶、关闭），内容为长方形快捷启动卡片。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createWorkspaceStore } from "@src/data/workspace-store";
import { t } from "@src/i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  openPluginSettings,
  openWorkspacePlugin,
  openWorkspacePreset,
  restartPluginInMode,
} from "@src/pages/workspace/workspace-actions";
import DockBar from "@src/components/DockBar.vue";
import { applyThemeLinksEvent } from "@src/theme-links";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import { PhArrowLeft, PhPushPin, PhSquaresFour, PhX } from "@phosphor-icons/vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId, true);
const { plugins, presets, dock, notice } = store;
const opening = ref(false);
const reordering = ref(false);
const pinned = ref(false);
// Windows 下避免透明 WebView2 闪窗，使用不透明背景近似毛玻璃；其它平台使用真半透明。
const opaqueShell = ref(false);
const shellStyle = computed(() =>
  opaqueShell.value
    ? { backgroundColor: "var(--background)" }
    : { backgroundColor: "color-mix(in srgb, var(--background) 74%, transparent)" },
);

// 标题栏拖动：调用宿主开始拖动当前窗口。
function startDragging(): void {
  void props.client.api.window.start_dragging().catch((error: unknown) => {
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

// 回到工作区主窗侧边栏：先聚焦/打开主窗，再取消拆出形态关闭当前 Dock 窗口。
async function backToSidebar(): Promise<void> {
  try {
    await props.client.api.workspace.open({ workspace_id: props.workspaceId });
    await props.client.api.dock.set({
      workspace_id: props.workspaceId,
      dock: { ...dock.value, detached: false },
    });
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
  void props.client.api.window
    .state()
    .then((state) => {
      opaqueShell.value = state.platform === "windows";
    })
    .catch(() => {
      opaqueShell.value = true;
    });
});

onBeforeUnmount(() => {
  for (const dispose of eventDisposers) {
    dispose();
  }
  store.dispose();
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--host flex h-screen w-screen flex-col overflow-hidden rounded-xl border border-border/50 text-foreground shadow-2xl"
    :class="opaqueShell ? '' : 'backdrop-blur-xl'"
    :style="shellStyle"
  >
    <div
      class="flex h-9 shrink-0 cursor-move select-none items-center justify-between gap-2 border-b border-border/40 px-2.5"
      :class="opaqueShell ? 'bg-background' : 'bg-background/40 backdrop-blur-md'"
      data-dock-titlebar="true"
      @pointerdown="startDragging"
    >
      <span class="flex min-w-0 items-center gap-1.5 text-xs font-medium text-foreground">
        <PhSquaresFour class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ t("workspaceDock.title") }}</span>
      </span>
      <span class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class="cogx-hover cogx-hover--subtle flex size-6 items-center justify-center rounded-md text-muted-foreground"
          :class="pinned ? 'bg-primary/15 text-primary' : ''"
          :title="pinned ? t('dockUi.unpin') : t('dockUi.pin')"
          :aria-label="pinned ? t('dockUi.unpin') : t('dockUi.pin')"
          @pointerdown.stop
          @click.stop="togglePinned"
        >
          <PhPushPin class="size-3.5" aria-hidden="true" />
        </button>
        <button
          type="button"
          class="cogx-hover cogx-hover--subtle flex size-6 items-center justify-center rounded-md text-muted-foreground"
          :title="t('dockUi.backToSidebar')"
          :aria-label="t('dockUi.backToSidebar')"
          @pointerdown.stop
          @click.stop="backToSidebar"
        >
          <PhArrowLeft class="size-3.5" aria-hidden="true" />
        </button>
        <button
          type="button"
          class="cogx-hover cogx-hover--subtle flex size-6 items-center justify-center rounded-md text-muted-foreground"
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
      <DockBar
        :plugins="plugins"
        :presets="presets"
        :dock="dock"
        :active-plugin-id="null"
        :active-preset-id="null"
        layout="cards"
        @select-plugin="selectPlugin"
        @select-preset="selectPreset"
        @reorder="saveOrder"
        @open-settings="handleOpenPluginSettings"
        @restart-plugin="handleRestartPlugin"
      />
      <Alert
        v-if="notice !== null"
        variant="destructive"
        class="fixed bottom-2 left-2 right-2 z-50 w-auto rounded-md px-2 py-1"
      >
        <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
      </Alert>
    </div>
  </div>
</template>
