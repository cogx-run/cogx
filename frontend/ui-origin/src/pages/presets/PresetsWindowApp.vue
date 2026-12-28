<script setup lang="ts">
// 独立场景预设窗口 Vue 组件：按槽位渲染插件 iframe 与 Solo 槽状态栏。

import { computed, onBeforeUnmount, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import { createWorkspaceStore } from "@src/data/workspace-store";
import { t } from "@src/i18n";
import { findPresetById } from "@src/ui/lookup";
import { openWorkspacePlugin } from "@src/pages/workspace/workspace-actions";
import PresetViewport from "@src/components/PresetViewport.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { applyThemeLinksEvent } from "@src/theme-links";
import { Alert, AlertDescription } from "@src/components/ui/alert";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  presetId: string;
  wallpaper?: boolean;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId);
const { plugins, presets, notice, ready } = store;
const opening = ref(false);

const currentPreset = computed(() => findPresetById(presets.value, props.presetId));

async function openPlugin(pluginId: string): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await openWorkspacePlugin(props.client.api, props.workspaceId, pluginId);
  } catch {
    // 唤醒失败由宿主通知窗反馈。
  } finally {
    opening.value = false;
  }
}

async function reopenSlot(pluginId: string): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    try {
      await props.client.api.preset.reopen_slot({
        workspace_id: props.workspaceId,
        preset_id: props.presetId,
        plugin_id: pluginId,
      });
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await Promise.all([store.refreshPresets(), store.refreshPlugins()]);
  } finally {
    opening.value = false;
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
    class="cogx-window-shell cogx-presets-window-app cogx-window-shell--host flex h-full w-full flex-col overflow-hidden"
    :class="props.wallpaper === true ? 'cogx-presets-window-app--wallpaper' : ''"
    data-cogx-presets-window
  >
    <WindowTitleBar
      v-if="props.wallpaper !== true"
      :client="client"
      :title="currentPreset?.name ?? t('presetsPage.empty')"
    />
    <div
      class="cogx-presets-window-app__content relative min-h-0 flex-1 overflow-hidden"
      :class="props.wallpaper === true ? 'bg-black' : 'bg-muted text-foreground'"
      data-cogx-presets-content
    >
      <PresetViewport
        v-if="ready && currentPreset !== null"
        :preset="currentPreset"
        :plugins="plugins"
        :wallpaper="props.wallpaper === true"
        @open-plugin="openPlugin"
        @reopen-slot="reopenSlot"
      />
      <div
        v-else-if="ready"
        class="cogx-presets-window-app__empty flex h-full w-full items-center justify-center text-sm text-muted-foreground"
      >
        {{ t("presetsPage.empty") }}
      </div>
      <Alert
        v-if="notice !== null"
        variant="destructive"
        class="fixed bottom-3 left-1/2 z-50 w-auto -translate-x-1/2 rounded-md px-3 py-1.5 shadow-sm"
      >
        <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
      </Alert>
    </div>
  </div>
</template>
