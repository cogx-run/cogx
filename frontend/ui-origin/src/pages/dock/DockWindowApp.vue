<script setup lang="ts">
// 独立程序坞窗口 Vue 组件：浮窗图标、拖拽排序、超出显示“更多”完整入口列表。

import { onBeforeUnmount, ref } from "vue";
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
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { applyThemeLinksEvent } from "@src/theme-links";
import { Alert, AlertDescription } from "@src/components/ui/alert";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId, true);
const { plugins, presets, dock, notice } = store;
const opening = ref(false);
const reordering = ref(false);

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

onBeforeUnmount(() => {
  for (const dispose of eventDisposers) {
    dispose();
  }
  store.dispose();
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--host flex h-screen w-screen flex-col overflow-hidden"
  >
    <WindowTitleBar :client="client" title="" mode="compact" />
    <div class="relative min-h-0 flex-1 overflow-hidden bg-card text-foreground">
      <DockBar
        :plugins="plugins"
        :presets="presets"
        :dock="dock"
        :active-plugin-id="null"
        :active-preset-id="null"
        overflow-more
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
