<script setup lang="ts">
// 独立场景预设窗口 Vue 组件：按槽位渲染作品 iframe 与 Solo 槽状态栏。

import { computed, onMounted, ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { findPresetById } from "@src/ui/lookup";
import PresetViewport from "@src/components/PresetViewport.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { refreshThemeLinks } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  presetId: string;
}>();

const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const notice = ref<string | null>(null);
const opening = ref(false);

const currentPreset = computed(() => findPresetById(presets.value, props.presetId));

async function refresh(): Promise<void> {
  try {
    const [nextPlugins, nextPresets] = await Promise.all([
      loadPluginModels(props.client.api, props.workspaceId),
      props.client.api.preset.list({ workspace_id: props.workspaceId }),
    ]);
    plugins.value = nextPlugins;
    presets.value = nextPresets.presets;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function openPlugin(pluginId: string): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    await props.client.api.plugin.open({
      workspace_id: props.workspaceId,
      plugin_id: pluginId,
    });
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
    await refresh();
  } finally {
    opening.value = false;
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
  if (event === "plugins-changed" || event === "presets-changed") {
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
    <WindowTitleBar :client="client" :title="currentPreset?.name ?? t('presetsPage.empty')" />
    <div class="relative min-h-0 flex-1 overflow-hidden bg-muted text-foreground">
      <PresetViewport
        v-if="currentPreset !== null"
        :preset="currentPreset"
        :plugins="plugins"
        @open-plugin="openPlugin"
        @reopen-slot="reopenSlot"
      />
      <div
        v-else
        class="flex h-full w-full items-center justify-center text-sm text-muted-foreground"
      >
        {{ t("presetsPage.empty") }}
      </div>
      <p
        v-if="notice !== null"
        class="fixed bottom-3 left-1/2 z-50 -translate-x-1/2 rounded-md border border-destructive/30 bg-destructive/10 px-3 py-1.5 text-xs text-destructive shadow-sm"
      >
        {{ notice }}
      </p>
    </div>
  </div>
</template>
