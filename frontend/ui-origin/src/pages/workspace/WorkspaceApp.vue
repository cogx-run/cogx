<script setup lang="ts">
// 工作区主窗 Vue 外壳：两栏布局、左栏 Dock 与资源管理器、右侧插件/预设/文件标签页。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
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
  pushPresetFocusId,
  pushWorkspaceId,
  shouldKeepPluginView,
  shouldKeepPresetView,
} from "@src/pages/workspace/active-view";
import {
  closeWorkspacePlugin,
  closeWorkspacePreset,
  loadWorkspaceData,
  openWorkspacePlugin,
  openWorkspacePreset,
  reopenWorkspacePresetSlot,
  saveWorkspaceDock,
} from "@src/pages/workspace/workspace-actions";
import { WorkspaceFrames } from "@src/pages/workspace/frames";
import {
  closeWorkspaceTab,
  fileTab,
  initialWorkspaceTabs,
  openWorkspaceTab,
  pluginTab,
  presetTab,
  reconcileWorkspaceTabs,
  reorderWorkspaceTabs,
} from "@src/pages/workspace/workspace-tabs";
import type { FileTab, WorkspaceTab } from "@src/pages/workspace/workspace-tabs";
import HostShell from "@src/components/shell/HostShell.vue";
import ShellTabs from "@src/components/shell/ShellTabs.vue";
import type { ShellTab } from "@src/components/shell/types";
import { useSidebarPreference } from "@src/components/shell/useSidebarPreference";
import PresetViewport from "@src/components/PresetViewport.vue";
import FilePreview from "@src/components/workspace/FilePreview.vue";
import WorkspaceDock from "@src/components/workspace/WorkspaceDock.vue";
import WorkspaceExplorer from "@src/components/workspace/WorkspaceExplorer.vue";
import { applyThemeLinksEvent } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const dockConfig = ref<DockConfig>({ detached: false, edge: "left", items: [], hidden: [] });
const tabs = ref<WorkspaceTab[]>([]);
const activeTabId = ref<string | null>(null);
const notice = ref<string | null>(null);
const sidebar = useSidebarPreference(
  props.client,
  "workspace_sidebar_collapsed",
  (message: string) => {
    notice.value = message;
  },
);
const sidebarCollapsed = sidebar.collapsed;
const opening = ref(false);
const closingIds = ref<{ [id: string]: boolean }>({});
const frameHost = ref<HTMLElement | null>(null);
let frames: WorkspaceFrames | null = null;
let disposePush: (() => void) | null = null;
let initialTabsOpened = false;

function pluginById(pluginId: string): PluginViewModel | null {
  return findPluginById(plugins.value, pluginId);
}

function presetById(presetId: string): PresetView | null {
  return findPresetById(presets.value, presetId);
}

function tabTitle(tab: WorkspaceTab): string {
  if (tab.kind === "plugin") {
    return pluginById(tab.pluginId)?.title ?? "CogX";
  }
  if (tab.kind === "preset") {
    return presetById(tab.presetId)?.name ?? t("workspacePage.presetFallback");
  }
  return tab.title;
}

const shellTabs = computed<ShellTab[]>(() =>
  tabs.value.map((tab) => ({ id: tab.id, title: tabTitle(tab), closable: true })),
);

const activeTab = computed<WorkspaceTab | null>(() => {
  const id = activeTabId.value;
  if (id === null) {
    return null;
  }
  return tabs.value.find((tab) => tab.id === id) ?? null;
});

const activePluginId = computed(() =>
  activeTab.value?.kind === "plugin" ? activeTab.value.pluginId : null,
);
const activePresetId = computed(() =>
  activeTab.value?.kind === "preset" ? activeTab.value.presetId : null,
);

const presetViews = computed(() => {
  const items: Array<{ id: string; preset: PresetView }> = [];
  for (const tab of tabs.value) {
    if (tab.kind !== "preset") {
      continue;
    }
    const preset = presetById(tab.presetId);
    if (preset !== null) {
      items.push({ id: tab.id, preset });
    }
  }
  return items;
});

const fileViews = computed(() => {
  const items: FileTab[] = [];
  for (const tab of tabs.value) {
    if (tab.kind === "file") {
      items.push(tab);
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
  if (active?.kind === "plugin") {
    const plugin = pluginById(active.pluginId);
    if (plugin !== null) {
      frames.mountPluginFrame(plugin, active.pluginId);
    }
  }
  for (const pluginId of frames.pluginIds()) {
    const frame = frames.frame(pluginId);
    if (frame === undefined) {
      continue;
    }
    frame.style.display =
      active?.kind === "plugin" && active.pluginId === pluginId ? "block" : "none";
  }
}

function activateTab(id: string): void {
  if (!tabs.value.some((tab) => tab.id === id)) {
    return;
  }
  activeTabId.value = id;
  renderActiveView();
}

function openTab(tab: WorkspaceTab): void {
  tabs.value = openWorkspaceTab(tabs.value, tab);
  activeTabId.value = tab.id;
  renderActiveView();
}

function removeTab(id: string): void {
  const result = closeWorkspaceTab(tabs.value, activeTabId.value, id);
  tabs.value = result.tabs;
  activeTabId.value = result.activeId;
  renderActiveView();
}

function reorderTabs(orderedIds: string[]): void {
  tabs.value = reorderWorkspaceTabs(tabs.value, orderedIds);
}

// 首次载入时把运行中的嵌入预设与保活插件打开为标签。
function openInitialTabs(): void {
  const initial = initialWorkspaceTabs(presets.value, plugins.value);
  if (initial.length === 0) {
    return;
  }
  tabs.value = initial;
  activeTabId.value = initial[0]?.id ?? null;
}

// 数据刷新后清理已失效的插件/预设标签与 iframe，保留文件标签。
function reconcileTabs(): void {
  const result = reconcileWorkspaceTabs(
    tabs.value,
    (pluginId: string) => shouldKeepPluginView(pluginById(pluginId)),
    (presetId: string) => shouldKeepPresetView(presetById(presetId)),
  );
  for (const pluginId of result.removedPluginIds) {
    frames?.removeFrame(pluginId);
  }
  tabs.value = result.tabs;
  if (!initialTabsOpened) {
    initialTabsOpened = true;
    if (tabs.value.length === 0) {
      openInitialTabs();
    }
  }
  if (activeTabId.value !== null && !tabs.value.some((tab) => tab.id === activeTabId.value)) {
    activeTabId.value = tabs.value[0]?.id ?? null;
  }
  if (frames !== null) {
    for (const pluginId of frames.pluginIds()) {
      const open = tabs.value.some((tab) => tab.kind === "plugin" && tab.pluginId === pluginId);
      if (!open) {
        frames.removeFrame(pluginId);
      }
    }
  }
  renderActiveView();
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
  reconcileTabs();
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

// 点击 Dock 插件：Solo 聚焦独立窗口；Dock 形态打开或激活标签；预设归属聚焦预设标签。
async function selectPlugin(plugin: PluginViewModel): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    if (plugin.running && plugin.running_mode === "solo") {
      try {
        await openWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
      } catch {
        // 唤醒失败由宿主通知窗反馈。
      }
      await refreshData();
      return;
    }
    if (plugin.running && shouldKeepPluginView(plugin)) {
      openTab(pluginTab(plugin.plugin_id));
      return;
    }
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
        openTab(presetTab(preset.preset_id));
      }
      return;
    }
    if (updated.running_mode === "solo") {
      return;
    }
    if (shouldKeepPluginView(updated)) {
      openTab(pluginTab(updated.plugin_id));
    }
  } finally {
    opening.value = false;
  }
}

// 点击 Dock 预设：Dock 形态打开或激活标签；Solo 形态打开或聚焦独立预设窗。
async function selectPreset(preset: PresetView): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  try {
    notice.value = null;
    if (preset.running && preset.running_place === "embedded") {
      openTab(presetTab(preset.preset_id));
      return;
    }
    let updated: PresetView | null = null;
    try {
      updated = await openWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
    } catch (error) {
      notice.value = errorMessage(error);
      return;
    }
    await refreshData();
    if (updated.running_place !== "window") {
      openTab(presetTab(preset.preset_id));
    }
  } finally {
    opening.value = false;
  }
}

async function closeTab(id: string): Promise<void> {
  const tab = tabs.value.find((item) => item.id === id);
  if (tab === undefined) {
    return;
  }
  if (tab.kind === "file") {
    removeTab(id);
    return;
  }
  if (closingIds.value[id] === true) {
    return;
  }
  closingIds.value = { ...closingIds.value, [id]: true };
  try {
    notice.value = null;
    if (tab.kind === "plugin") {
      try {
        await closeWorkspacePlugin(props.client.api, props.workspaceId, tab.pluginId);
      } catch (error) {
        notice.value = errorMessage(error);
        return;
      }
      frames?.removeFrame(tab.pluginId);
    } else {
      try {
        await closeWorkspacePreset(props.client.api, props.workspaceId, tab.presetId);
      } catch (error) {
        notice.value = errorMessage(error);
        return;
      }
    }
    removeTab(id);
    await refreshData();
  } finally {
    const next = { ...closingIds.value };
    delete next[id];
    closingIds.value = next;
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

function openFile(path: string, name: string): void {
  openTab(fileTab(path, name));
}

function chooseDockPlugin(plugin: PluginViewModel, closeOverlay: () => void): void {
  closeOverlay();
  void selectPlugin(plugin);
}

function chooseDockPreset(preset: PresetView, closeOverlay: () => void): void {
  closeOverlay();
  void selectPreset(preset);
}

function chooseFile(path: string, name: string, closeOverlay: () => void): void {
  closeOverlay();
  openFile(path, name);
}

function handleSidebarCollapsed(next: boolean): void {
  void sidebar.setCollapsed(next);
}

// 聚焦嵌入主窗的预设标签：先刷新数据，仅当预设仍嵌入运行时打开标签。
async function focusPresetTab(presetId: string): Promise<void> {
  await refreshData();
  if (!shouldKeepPresetView(presetById(presetId))) {
    return;
  }
  openTab(presetTab(presetId));
}

onMounted(() => {
  if (frameHost.value !== null) {
    frames = new WorkspaceFrames(frameHost.value);
  }
  disposePush = props.client.api.onPush((event: string, data: JsonValue) => {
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
    if (event === "theme-links") {
      applyThemeLinksEvent(data);
      return;
    }
    if (event === "preset-focus") {
      const presetId = pushPresetFocusId(data, props.workspaceId);
      if (presetId !== null) {
        void focusPresetTab(presetId);
      }
    }
  });
  props.client.onOpen(() => {
    void refreshData();
  });
  void sidebar.load();
  void refreshData();
});

onBeforeUnmount(() => {
  if (disposePush !== null) {
    disposePush();
    disposePush = null;
  }
});
</script>

<template>
  <HostShell
    :client="client"
    :collapsed="sidebarCollapsed"
    :hide-when-collapsed="dockConfig.detached"
    sidebar-width="240px"
    @update:collapsed="handleSidebarCollapsed"
  >
    <template #tabs>
      <ShellTabs
        :tabs="shellTabs"
        :active-id="activeTabId"
        @select="activateTab"
        @close="closeTab"
        @reorder="reorderTabs"
      />
    </template>
    <template #sidebar="{ rail, closeOverlay }">
      <div class="flex h-full flex-col overflow-y-auto">
        <WorkspaceDock
          v-if="!dockConfig.detached"
          :plugins="plugins"
          :presets="presets"
          :dock="dockConfig"
          :active-plugin-id="activePluginId"
          :active-preset-id="activePresetId"
          :rail="rail"
          @select-plugin="(plugin: PluginViewModel) => chooseDockPlugin(plugin, closeOverlay)"
          @select-preset="(preset: PresetView) => chooseDockPreset(preset, closeOverlay)"
          @reorder="saveDockItems"
        />
        <div v-if="!rail" class="border-t border-sidebar-border">
          <WorkspaceExplorer
            :client="client"
            @open-file="(path: string, name: string) => chooseFile(path, name, closeOverlay)"
          />
        </div>
      </div>
    </template>
    <div class="relative flex min-h-0 flex-1 flex-col overflow-hidden bg-background">
      <div
        v-if="notice !== null"
        class="shrink-0 border-b border-destructive/30 bg-destructive/10 px-4 py-2 text-xs text-destructive"
      >
        {{ notice }}
      </div>
      <div class="relative min-h-0 flex-1 overflow-hidden bg-background">
        <div ref="frameHost" class="absolute inset-0"></div>
        <PresetViewport
          v-for="item in presetViews"
          :key="item.id"
          v-show="activeTabId === item.id"
          class="absolute inset-0"
          :preset="item.preset"
          :plugins="plugins"
          @open-plugin="openPluginForReason"
          @reopen-slot="(pluginId: string) => reopenSlot(item.preset.preset_id, pluginId)"
        />
        <FilePreview
          v-for="tab in fileViews"
          :key="tab.id"
          v-show="activeTabId === tab.id"
          class="absolute inset-0"
          :client="client"
          :path="tab.path"
          :title="tab.title"
        />
        <div
          v-if="tabs.length === 0"
          class="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-background p-6 text-center"
        >
          <h2 class="text-base font-medium text-foreground">
            {{ t("workspacePage.emptyTitle") }}
          </h2>
          <p class="max-w-md text-sm text-muted-foreground">{{ t("workspacePage.emptyDesc") }}</p>
        </div>
      </div>
    </div>
  </HostShell>
</template>
