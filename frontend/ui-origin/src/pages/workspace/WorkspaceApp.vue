<script setup lang="ts">
// 工作区主窗 Vue 外壳：标题条、提示条、程序坞、保活插件 iframe 与场景预设嵌入视图。

import { computed, onMounted, ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { t } from "@src/i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { findPluginById, findPresetById } from "@src/ui/lookup";
import {
  pickInitialActiveView,
  pushPresetFocusId,
  pushWorkspaceId,
  shouldKeepPluginView,
  shouldKeepPresetView,
} from "@src/pages/workspace/active-view";
import type { ActiveView } from "@src/pages/workspace/active-view";
import {
  closeWorkspacePlugin,
  loadWorkspaceData,
  openWorkspacePlugin,
  openWorkspacePreset,
  reopenWorkspacePresetSlot,
  saveWorkspaceDock,
} from "@src/pages/workspace/workspace-actions";
import { WorkspaceFrames } from "@src/pages/workspace/frames";
import { Button } from "@src/components/ui/button";
import DockBar from "@src/components/DockBar.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { refreshThemeLinks } from "@src/theme-links";
import PresetViewport from "@src/components/PresetViewport.vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const dockConfig = ref<DockConfig>({ detached: false, edge: "left", items: [], hidden: [] });
const activeView = ref<ActiveView>(null);
const notice = ref<string | null>(null);
const opening = ref(false);
const closing = ref(false);
const frameHost = ref<HTMLElement | null>(null);
let frames: WorkspaceFrames | null = null;

const activePluginId = computed(() =>
  activeView.value?.kind === "plugin" ? activeView.value.pluginId : null,
);
const activePresetId = computed(() =>
  activeView.value?.kind === "preset" ? activeView.value.presetId : null,
);
const keepPresets = computed(() => presets.value.filter(shouldKeepPresetView));

const headerTitle = computed(() => {
  const view = activeView.value;
  if (view === null) {
    return "CogX";
  }
  if (view.kind === "plugin") {
    const plugin = pluginById(view.pluginId);
    return plugin?.title ?? "CogX";
  }
  const preset = presetById(view.presetId);
  return preset?.name ?? t("workspacePage.presetFallback");
});

const showClose = computed(() => activeView.value?.kind === "plugin");

function pluginById(pluginId: string): PluginViewModel | null {
  return findPluginById(plugins.value, pluginId);
}

function presetById(presetId: string): PresetView | null {
  return findPresetById(presets.value, presetId);
}

// 按当前激活视图同步保活 iframe 的显示状态，并懒创建目标插件页面。
function renderActiveView(): void {
  if (frames === null) {
    return;
  }
  const view = activeView.value;
  if (view?.kind === "plugin") {
    const plugin = pluginById(view.pluginId);
    if (plugin !== null) {
      frames.mountPluginFrame(plugin, view.pluginId);
    }
  }
  for (const pluginId of frames.pluginIds()) {
    const frame = frames.frame(pluginId);
    if (frame === undefined) {
      continue;
    }
    frame.style.display = view?.kind === "plugin" && view.pluginId === pluginId ? "block" : "none";
  }
}

// 清理已失效的插件 iframe 与激活视图，保证保活内容与当前状态一致。
function reconcileViews(): void {
  if (frames !== null) {
    for (const pluginId of frames.pluginIds()) {
      const plugin = pluginById(pluginId);
      if (!shouldKeepPluginView(plugin)) {
        frames.removeFrame(pluginId);
      }
    }
  }
  if (activeView.value?.kind === "plugin") {
    const id = activeView.value.pluginId;
    if (!shouldKeepPluginView(pluginById(id))) {
      activeView.value = null;
    }
  }
  if (activeView.value?.kind === "preset") {
    const preset = presetById(activeView.value.presetId);
    if (!shouldKeepPresetView(preset)) {
      activeView.value = null;
    }
  }
  if (activeView.value === null) {
    activeView.value = pickInitialActiveView(presets.value, plugins.value);
  }
}

async function refreshData(): Promise<void> {
  try {
    const snapshot = await loadWorkspaceData(props.client.api, props.workspaceId);
    plugins.value = snapshot.plugins;
    presets.value = snapshot.presets;
    dockConfig.value = snapshot.dock;
  } catch (error) {
    notice.value = errorMessage(error);
    return;
  }
  reconcileViews();
  renderActiveView();
}

async function saveDockItems(items: DockItem[]): Promise<void> {
  try {
    dockConfig.value = await saveWorkspaceDock(
      props.client.api,
      props.workspaceId,
      dockConfig.value,
      items,
    );
  } catch (error) {
    notice.value = errorMessage(error);
    return;
  }
  await refreshData();
}

async function selectPlugin(plugin: PluginViewModel): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    try {
      await openWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
    } catch {
      // 唤醒失败由宿主弹通知窗说明原因，这里不重复提示。
      return;
    }
    await refreshData();
    const updated = pluginById(plugin.plugin_id);
    if (updated === null) {
      return;
    }
    if (updated.running_preset_id !== null) {
      const preset = presetById(updated.running_preset_id);
      if (preset !== null && preset.running_place !== "window") {
        activeView.value = { kind: "preset", presetId: preset.preset_id };
      }
    } else if (updated.running_mode !== "solo") {
      activeView.value = { kind: "plugin", pluginId: updated.plugin_id };
    }
    renderActiveView();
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
    let updated: PresetView | null = null;
    try {
      updated = await openWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
    } catch (error) {
      notice.value = errorMessage(error);
      return;
    }
    await refreshData();
    if (updated.running_place !== "window") {
      activeView.value = { kind: "preset", presetId: preset.preset_id };
    }
    renderActiveView();
  } finally {
    opening.value = false;
  }
}

async function reopenSlot(presetId: string, pluginId: string): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    try {
      await reopenWorkspacePresetSlot(props.client.api, props.workspaceId, presetId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refreshData();
  } finally {
    opening.value = false;
  }
}

async function openPluginForReason(pluginId: string): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    try {
      await openWorkspacePlugin(props.client.api, props.workspaceId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refreshData();
  } finally {
    opening.value = false;
  }
}

async function closeCurrent(): Promise<void> {
  if (activeView.value?.kind !== "plugin" || closing.value) {
    return;
  }
  const pluginId = activeView.value.pluginId;
  closing.value = true;
  try {
    notice.value = null;
    try {
      await closeWorkspacePlugin(props.client.api, props.workspaceId, pluginId);
    } catch (error) {
      notice.value = errorMessage(error);
      return;
    }
    frames?.removeFrame(pluginId);
    activeView.value = null;
    await refreshData();
  } finally {
    closing.value = false;
  }
}

onMounted(() => {
  if (frameHost.value !== null) {
    frames = new WorkspaceFrames(frameHost.value);
  }
  props.client.api.onPush((event: string, data: JsonValue) => {
    if (event === "language-changed") {
      notice.value = null;
      renderActiveView();
      return;
    }
    if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
      const changedWorkspace = pushWorkspaceId(data);
      if (changedWorkspace === null || changedWorkspace === props.workspaceId) {
        void refreshData();
      }
      return;
    }
    if (event === "theme-changed") {
      if (pushWorkspaceId(data) === props.workspaceId) {
        void refreshThemeLinks(props.client);
      }
      return;
    }
    if (event === "preset-focus") {
      const presetId = pushPresetFocusId(data, props.workspaceId);
      if (presetId !== null) {
        activeView.value = { kind: "preset", presetId };
        void refreshData();
      }
    }
  });
  props.client.onOpen(() => {
    void refreshData();
  });
  void refreshData();
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--host flex h-screen w-screen flex-col overflow-hidden"
  >
    <WindowTitleBar :client="client" :title="headerTitle" />
    <div class="relative min-h-0 flex-1 overflow-hidden">
      <div
        class="flex h-full min-w-0 flex-col"
        :class="{ 'cogx-workspace-content': !dockConfig.detached }"
      >
        <header
          class="flex h-12 shrink-0 items-center justify-between border-b border-border bg-background px-4"
        >
          <span class="truncate text-sm font-medium text-foreground">{{ headerTitle }}</span>
          <Button
            v-if="showClose"
            variant="outline"
            size="sm"
            class="border-destructive/40 text-destructive hover:bg-destructive/10"
            :loading="closing"
            @click="closeCurrent"
          >
            {{ t("workspacePage.closePlugin") }}
          </Button>
        </header>
        <div
          v-if="notice !== null"
          class="shrink-0 border-b border-destructive/30 bg-destructive/10 px-4 py-2 text-xs text-destructive"
        >
          {{ notice }}
        </div>
        <div class="relative min-h-0 flex-1 overflow-hidden bg-background">
          <div ref="frameHost" class="absolute inset-0"></div>
          <PresetViewport
            v-for="preset in keepPresets"
            :key="preset.preset_id"
            v-show="activePresetId === preset.preset_id"
            class="absolute inset-0"
            :preset="preset"
            :plugins="plugins"
            @open-plugin="openPluginForReason"
            @reopen-slot="(pluginId: string) => reopenSlot(preset.preset_id, pluginId)"
          />
          <div
            v-if="activeView === null"
            class="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-background p-6 text-center"
          >
            <h2 class="text-base font-medium text-foreground">
              {{ t("workspacePage.emptyTitle") }}
            </h2>
            <p class="max-w-md text-sm text-muted-foreground">{{ t("workspacePage.emptyDesc") }}</p>
          </div>
        </div>
      </div>
      <aside v-if="!dockConfig.detached" class="absolute bottom-0 left-0 top-0 z-50 w-[72px]">
        <DockBar
          :plugins="plugins"
          :presets="presets"
          :dock="dockConfig"
          :active-plugin-id="activePluginId"
          :active-preset-id="activePresetId"
          @select-plugin="selectPlugin"
          @select-preset="selectPreset"
          @reorder="saveDockItems"
        />
      </aside>
    </div>
  </div>
</template>
