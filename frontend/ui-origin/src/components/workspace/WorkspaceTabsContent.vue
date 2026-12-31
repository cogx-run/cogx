<script setup lang="ts">
// 工作区标签页内容区：完全由 Rust 推送的标签快照驱动，负责插件 iframe、预设视口与文件预览渲染。
// 不依赖插件坞与文件列表，后续标签页独立成窗口或由插件处理器接管时只替换这一层。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { WorkspaceTabView } from "@cogx/shared/types/WorkspaceTabView";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { t } from "@src/i18n";
import { findPluginById, findPresetById } from "@src/ui/lookup";
import { WorkspaceFrames } from "@src/pages/workspace/frames";
import PresetViewport from "@src/components/PresetViewport.vue";
import { Button } from "@src/components/ui/button";
import FilePreview from "@src/components/workspace/FilePreview.vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  tabs: WorkspaceTabView[];
  activeTabId: string | null;
  plugins: PluginViewModel[];
  presets: PresetView[];
  ready?: boolean;
}>();

const emit = defineEmits<{
  "open-plugin": [pluginId: string];
  "reopen-slot": [presetId: string, pluginId: string];
  error: [error: unknown];
}>();

// 空态按钮：跳转到工作区插件管理页。
async function openPluginManager(): Promise<void> {
  try {
    await props.client.api.view.open_control_settings({
      workspace_id: props.workspaceId,
      panel: "plugins",
    });
  } catch (error) {
    emit("error", error);
  }
}

// 空态按钮：跳转到 CogX 工坊首页。
async function openWorkshop(): Promise<void> {
  try {
    await props.client.api.view.open_workshop();
  } catch (error) {
    emit("error", error);
  }
}

// 空态按钮：用系统资源管理器打开工作区目录。
async function openWorkspaceDir(): Promise<void> {
  try {
    await props.client.api.workspace.open_dir({ workspace_id: props.workspaceId });
  } catch (error) {
    emit("error", error);
  }
}

const frameHost = ref<HTMLElement | null>(null);
let frames: WorkspaceFrames | null = null;

function pluginById(pluginId: string): PluginViewModel | null {
  return findPluginById(props.plugins, pluginId);
}

function presetById(presetId: string): PresetView | null {
  return findPresetById(props.presets, presetId);
}

const activeTab = computed<WorkspaceTabView | null>(() => {
  const id = props.activeTabId;
  if (id === null) {
    return null;
  }
  return props.tabs.find((tab) => tab.tab_id === id) ?? null;
});

const presetViews = computed(() => {
  const items: Array<{ id: string; preset: PresetView }> = [];
  for (const tab of props.tabs) {
    if (tab.kind !== "preset") {
      continue;
    }
    const preset = presetById(tab.preset_id ?? "");
    if (preset !== null) {
      items.push({ id: tab.tab_id, preset });
    }
  }
  return items;
});

const fileViews = computed(() => {
  const items: Array<{ id: string; path: string; title: string }> = [];
  for (const tab of props.tabs) {
    if (tab.kind === "file" && tab.path !== null) {
      items.push({ id: tab.tab_id, path: tab.path, title: tab.title });
    }
  }
  return items;
});

// 按当前激活标签同步插件 iframe 显示状态，并懒创建目标插件页面。
function renderActiveView(): void {
  if (frames === null) {
    return;
  }
  const active = activeTab.value;
  if (active?.kind === "plugin" && active.plugin_id !== null) {
    const plugin = pluginById(active.plugin_id);
    if (plugin !== null) {
      frames.mountPluginFrame(plugin, active.plugin_id);
    }
  }
  for (const pluginId of frames.pluginIds()) {
    const frame = frames.frame(pluginId);
    if (frame === undefined) {
      continue;
    }
    frame.style.display =
      active?.kind === "plugin" && active.plugin_id === pluginId ? "block" : "none";
  }
}

// 标签关闭后回收不再对应标签的插件 iframe。
function cleanupFrames(): void {
  if (frames === null) {
    return;
  }
  for (const pluginId of frames.pluginIds()) {
    const open = props.tabs.some((tab) => tab.kind === "plugin" && tab.plugin_id === pluginId);
    if (!open) {
      frames.removeFrame(pluginId);
    }
  }
}

watch(
  () => [props.tabs, props.activeTabId, props.plugins],
  () => {
    cleanupFrames();
    renderActiveView();
  },
  { flush: "post" },
);

onMounted(() => {
  if (frameHost.value !== null) {
    frames = new WorkspaceFrames(frameHost.value);
  }
  renderActiveView();
});

onBeforeUnmount(() => {
  if (frames !== null) {
    for (const pluginId of frames.pluginIds()) {
      frames.removeFrame(pluginId);
    }
    frames = null;
  }
});
</script>

<template>
  <div
    class="cogx-workspace-tabs-content relative flex min-h-0 flex-1 flex-col overflow-hidden bg-background"
  >
    <div
      class="cogx-workspace-tabs-content__viewport relative min-h-0 flex-1 overflow-hidden bg-background"
    >
      <div ref="frameHost" class="cogx-workspace-tabs-content__frame-host absolute inset-0"></div>
      <PresetViewport
        v-for="item in presetViews"
        :key="item.id"
        v-show="activeTabId === item.id"
        class="absolute inset-0"
        :preset="item.preset"
        :plugins="plugins"
        @open-plugin="(pluginId: string) => emit('open-plugin', pluginId)"
        @reopen-slot="(pluginId: string) => emit('reopen-slot', item.preset.preset_id, pluginId)"
      />
      <FilePreview
        v-for="tab in fileViews"
        :key="tab.id"
        v-show="activeTabId === tab.id"
        class="absolute inset-0"
        :client="client"
        :workspace-id="workspaceId"
        :path="tab.path"
        :title="tab.title"
      />
      <div
        v-if="props.ready !== false && tabs.length === 0"
        class="cogx-workspace-tabs-content__empty absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-background p-6 text-center"
      >
        <h2 class="cogx-workspace-tabs-content__empty-title text-base font-medium text-foreground">
          {{ t("workspacePage.emptyTitle") }}
        </h2>
        <p class="cogx-workspace-tabs-content__empty-desc max-w-md text-sm text-muted-foreground">
          {{ t("workspacePage.emptyDesc") }}
        </p>
        <div
          class="cogx-workspace-tabs-content__empty-actions flex flex-wrap items-center justify-center gap-2"
        >
          <Button
            variant="outline"
            size="sm"
            bem="cogx-workspace-tabs-content__empty-plugins-button"
            @click="openPluginManager"
          >
            {{ t("workspacePage.emptyPluginsAction") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-workspace-tabs-content__empty-workshop-button"
            @click="openWorkshop"
          >
            {{ t("workspacePage.emptyDiscoverAction") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-workspace-tabs-content__empty-open-dir-button"
            @click="openWorkspaceDir"
          >
            {{ t("workspacePage.emptyOpenDirAction") }}
          </Button>
        </div>
      </div>
    </div>
  </div>
</template>
