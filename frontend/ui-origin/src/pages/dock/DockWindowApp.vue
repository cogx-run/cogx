<script setup lang="ts">
// 独立程序坞窗口 Vue 组件：浮窗图标、拖拽排序、超出显示“更多”完整入口列表。

import { onMounted, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { t } from "@src/i18n";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import DockBar from "@src/components/DockBar.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { refreshThemeLinks } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const EMPTY_DOCK: DockConfig = { detached: true, edge: "left", items: [], hidden: [] };
const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const dock = ref<DockConfig>(EMPTY_DOCK);
const notice = ref<string | null>(null);
const opening = ref(false);
const reordering = ref(false);

async function refresh(): Promise<void> {
  try {
    const [nextPlugins, nextPresets, nextDock] = await Promise.all([
      loadPluginModels(props.client.api, props.workspaceId),
      props.client.api.preset.list({ workspace_id: props.workspaceId }),
      props.client.api.dock.get({ workspace_id: props.workspaceId }),
    ]);
    plugins.value = nextPlugins;
    presets.value = nextPresets.presets;
    dock.value = nextDock.dock;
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
    await props.client.api.plugin.open({
      workspace_id: props.workspaceId,
      plugin_id: plugin.plugin_id,
    });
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
    await props.client.api.preset.open({
      workspace_id: props.workspaceId,
      preset_id: preset.preset_id,
    });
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
    try {
      const result = await props.client.api.dock.set({
        workspace_id: props.workspaceId,
        dock: { ...dock.value, items },
      });
      dock.value = result.dock;
    } catch (error) {
      notice.value = errorMessage(error);
      return;
    }
    await refresh();
  } finally {
    reordering.value = false;
  }
}

function handlePush(event: string, data: JsonValue): void {
  if (event === "language-changed") {
    notice.value = null;
    return;
  }
  if (event === "theme-changed") {
    if (
      data !== null &&
      typeof data === "object" &&
      (data as Record<string, unknown>)["workspace_id"] === props.workspaceId
    ) {
      void refreshThemeLinks(props.client);
    }
    return;
  }
  if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
    void refresh();
  }
}

onMounted(() => {
  props.client.api.onPush(handlePush);
  props.client.onOpen(() => {
    void refresh();
  });
  void refresh();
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
      />
      <p
        v-if="notice !== null"
        class="fixed bottom-2 left-2 right-2 z-50 rounded-md border border-destructive/30 bg-destructive/10 px-2 py-1 text-xs text-destructive"
      >
        {{ notice }}
      </p>
    </div>
  </div>
</template>
