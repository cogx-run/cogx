<script setup lang="ts">
// 工作区主窗 Vue 外壳：两栏布局、左栏 Dock 与资源管理器、右侧插件/预设/文件标签页。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostClient } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { errorMessage } from "@cogx/ui-api";
import { PhFolderOpen, PhGear, PhMagnifyingGlass, PhXCircle } from "@phosphor-icons/vue";
import { createWorkspaceStore } from "@src/data/workspace-store";
import { t } from "@src/i18n";
import { findPluginById, findPresetById } from "@src/ui/lookup";
import {
  pushPresetFocusId,
  shouldKeepPluginView,
  shouldKeepPresetView,
} from "@src/pages/workspace/active-view";
import {
  closeWorkspacePlugin,
  closeWorkspacePreset,
  openPluginSettings,
  openWorkspacePlugin,
  openWorkspacePreset,
  openWorkspaceSettings,
  reopenWorkspacePresetSlot,
  restartPluginInMode,
} from "@src/pages/workspace/workspace-actions";
import { WorkspaceFrames } from "@src/pages/workspace/frames";
import {
  closeWorkspaceTab,
  fileTab,
  initialWorkspaceTabs,
  pluginTab,
  presetTab,
  reconcileWorkspaceTabs,
  reorderWorkspaceTabs,
} from "@src/pages/workspace/workspace-tabs";
import type { FileTab, WorkspaceTab } from "@src/pages/workspace/workspace-tabs";
import DockBar from "@src/components/DockBar.vue";
import HostShell from "@src/components/shell/HostShell.vue";
import ShellTabs from "@src/components/shell/ShellTabs.vue";
import type { ShellTab } from "@src/components/shell/types";
import { useSidebarPreference } from "@src/components/shell/useSidebarPreference";
import PresetViewport from "@src/components/PresetViewport.vue";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import FilePreview from "@src/components/workspace/FilePreview.vue";
import WorkspaceExplorer from "@src/components/workspace/WorkspaceExplorer.vue";
import WorkspaceSearchDialog from "@src/components/workspace/WorkspaceSearchDialog.vue";
import { applyThemeLinksEvent } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId);
const { plugins, presets, dock: dockConfig, notice } = store;
const tabs = ref<WorkspaceTab[]>([]);
const activeTabId = ref<string | null>(null);
const sidebar = useSidebarPreference(
  props.client,
  "workspace_sidebar_collapsed",
  (message: string) => {
    notice.value = message;
  },
);
const sidebarCollapsed = sidebar.collapsed;
const opening = ref(false);
const closingAll = ref(false);
const searchOpen = ref(false);
const closingIds = ref<{ [id: string]: boolean }>({});
const frameHost = ref<HTMLElement | null>(null);
let frames: WorkspaceFrames | null = null;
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
  if (!tabs.value.some((item) => item.id === tab.id)) {
    tabs.value = [...tabs.value, tab];
  }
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

async function saveDockItems(items: DockItem[]): Promise<void> {
  try {
    const result = await props.client.api.dock.set({
      workspace_id: props.workspaceId,
      dock: { ...dockConfig.value, items },
    });
    dockConfig.value = result.dock;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 互斥执行一次打开/关闭流程：进入时清理上一条提示，同一时间只允许一个流程。
async function runExclusive(action: () => Promise<void>): Promise<void> {
  if (opening.value) {
    return;
  }
  opening.value = true;
  notice.value = null;
  try {
    await action();
  } finally {
    opening.value = false;
  }
}

// 唤醒插件；失败原因由宿主通知窗反馈，这里只返回是否成功。
async function wakePlugin(pluginId: string): Promise<boolean> {
  try {
    await openWorkspacePlugin(props.client.api, props.workspaceId, pluginId);
    return true;
  } catch {
    return false;
  }
}

// 点击 Dock 插件：Solo 聚焦独立窗口；Dock 形态打开或激活标签；预设归属聚焦预设标签。
function selectPlugin(plugin: PluginViewModel): Promise<void> {
  return runExclusive(async () => {
    if (plugin.running && plugin.running_mode === "solo") {
      await wakePlugin(plugin.plugin_id);
      await store.refreshPlugins();
      return;
    }
    if (plugin.running && shouldKeepPluginView(plugin)) {
      openTab(pluginTab(plugin.plugin_id));
      return;
    }
    if (!(await wakePlugin(plugin.plugin_id))) {
      return;
    }
    await store.refreshPlugins();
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
    if (updated.running_mode !== "solo" && shouldKeepPluginView(updated)) {
      openTab(pluginTab(updated.plugin_id));
    }
  });
}

// 点击 Dock 预设：Dock 形态打开或激活标签；Solo 形态打开或聚焦独立预设窗。
function selectPreset(preset: PresetView): Promise<void> {
  return runExclusive(async () => {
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
    await store.refreshPresets();
    if (updated.running_place !== "window") {
      openTab(presetTab(preset.preset_id));
    }
  });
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
    if (tab.kind === "plugin") {
      await store.refreshPlugins();
    } else {
      await store.refreshPresets();
    }
  } finally {
    const next = { ...closingIds.value };
    delete next[id];
    closingIds.value = next;
  }
}

function reopenSlot(presetId: string, pluginId: string): Promise<void> {
  return runExclusive(async () => {
    try {
      await reopenWorkspacePresetSlot(props.client.api, props.workspaceId, presetId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await Promise.all([store.refreshPresets(), store.refreshPlugins()]);
  });
}

function openPluginForReason(pluginId: string): Promise<void> {
  return runExclusive(async () => {
    await wakePlugin(pluginId);
    await store.refreshPlugins();
  });
}

function openFile(path: string, name: string): void {
  openTab(fileTab(path, name));
}

function chooseDockPlugin(plugin: PluginViewModel, closeOverlay: () => void): void {
  closeOverlay();
  void selectPlugin(plugin);
}

// Dock 右键菜单：打开控制中心该工作区插件管理页并高亮插件。
function handleOpenPluginSettings(plugin: PluginViewModel): void {
  void openPluginSettings(props.client.api, props.workspaceId, plugin.plugin_id).catch(
    (error: unknown) => {
      notice.value = errorMessage(error);
    },
  );
}

// Dock 右键菜单：以指定形态启动或重启插件，并同步打开/关闭标签。
function handleRestartPlugin(plugin: PluginViewModel, mode: "solo" | "dock"): Promise<void> {
  return runExclusive(async () => {
    notice.value = null;
    try {
      await restartPluginInMode(props.client.api, props.workspaceId, plugin, mode);
    } catch (error) {
      notice.value = errorMessage(error);
      return;
    }
    await store.refreshPlugins();
    const updated = pluginById(plugin.plugin_id);
    if (
      updated !== null &&
      updated.running &&
      updated.running_mode === "dock" &&
      shouldKeepPluginView(updated)
    ) {
      openTab(pluginTab(updated.plugin_id));
    }
  });
}

// 左下角设置入口：打开控制中心该工作区设置页。
function handleOpenWorkspaceSettings(): void {
  void openWorkspaceSettings(props.client.api, props.workspaceId).catch((error: unknown) => {
    notice.value = errorMessage(error);
  });
}

// 在系统文件管理器中打开当前工作区目录。
function handleOpenWorkspaceDir(): void {
  void props.client.api.workspace
    .open_dir({ workspace_id: props.workspaceId })
    .catch((error: unknown) => {
      notice.value = errorMessage(error);
    });
}

// 关闭当前工作区的全部运行中预设与插件实例。
async function handleCloseAllPlugins(): Promise<void> {
  if (closingAll.value) {
    return;
  }
  closingAll.value = true;
  notice.value = null;
  try {
    const runningPresets = presets.value.filter((preset) => preset.running);
    for (const preset of runningPresets) {
      await closeWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
    }
    const runningPlugins = plugins.value.filter(
      (plugin) => plugin.running && plugin.running_preset_id === null,
    );
    for (const plugin of runningPlugins) {
      try {
        await closeWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
      } catch {
        // 单个插件关闭失败不阻断其余插件关闭，最终刷新后以宿主状态为准。
      }
    }
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    closingAll.value = false;
  }
}

function handleSearchSelectPlugin(plugin: PluginViewModel): void {
  searchOpen.value = false;
  void selectPlugin(plugin);
}

function handleSearchSelectFile(path: string, name: string): void {
  searchOpen.value = false;
  openFile(path, name);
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
  await store.refreshPresets();
  if (!shouldKeepPresetView(presetById(presetId))) {
    return;
  }
  openTab(presetTab(presetId));
}

watch(
  [plugins, presets, dockConfig],
  () => {
    reconcileTabs();
  },
  { flush: "post" },
);

const eventDisposers = [
  store.events.subscribe("language-changed", () => {
    notice.value = null;
    renderActiveView();
  }),
  store.events.subscribe("theme-links", (_event, data) => {
    applyThemeLinksEvent(data);
  }),
  store.events.subscribe("preset-focus", (_event, data) => {
    const presetId = pushPresetFocusId(data, props.workspaceId);
    if (presetId !== null) {
      void focusPresetTab(presetId);
    }
  }),
];

onMounted(() => {
  if (frameHost.value !== null) {
    frames = new WorkspaceFrames(frameHost.value);
  }
  void sidebar.load();
});

onBeforeUnmount(() => {
  for (const dispose of eventDisposers) {
    dispose();
  }
  store.dispose();
});
</script>

<template>
  <HostShell
    :client="client"
    :collapsed="sidebarCollapsed"
    :title="t('workspacePage.windowTitle')"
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
      <div class="flex h-full flex-col overflow-hidden">
        <div class="min-h-0 flex-1 overflow-y-auto">
          <DockBar
            v-if="!dockConfig.detached"
            :plugins="plugins"
            :presets="presets"
            :dock="dockConfig"
            :active-plugin-id="activePluginId"
            :active-preset-id="activePresetId"
            :layout="rail ? 'rail' : 'grid'"
            @select-plugin="(plugin: PluginViewModel) => chooseDockPlugin(plugin, closeOverlay)"
            @select-preset="(preset: PresetView) => chooseDockPreset(preset, closeOverlay)"
            @reorder="saveDockItems"
            @open-settings="handleOpenPluginSettings"
            @restart-plugin="handleRestartPlugin"
          />
          <div v-if="!rail" class="border-t border-sidebar-border">
            <WorkspaceExplorer
              :client="client"
              @open-file="(path: string, name: string) => chooseFile(path, name, closeOverlay)"
            />
          </div>
        </div>
        <div class="shrink-0 border-t border-sidebar-border p-2">
          <div
            :class="rail ? 'grid grid-cols-2 justify-items-center gap-1' : 'grid grid-cols-4 gap-1'"
          >
            <button
              type="button"
              :class="[
                'cogx-hover cogx-hover--subtle flex items-center justify-center rounded-md text-sidebar-foreground',
                rail ? 'size-6' : 'h-8 w-full',
              ]"
              :title="t('workspacePage.openSettings')"
              :aria-label="t('workspacePage.openSettings')"
              @click="handleOpenWorkspaceSettings"
            >
              <PhGear class="size-4 shrink-0" aria-hidden="true" />
            </button>
            <button
              type="button"
              :class="[
                'cogx-hover cogx-hover--subtle flex items-center justify-center rounded-md text-sidebar-foreground',
                rail ? 'size-6' : 'h-8 w-full',
              ]"
              :title="t('workspacePage.openWorkspaceDir')"
              :aria-label="t('workspacePage.openWorkspaceDir')"
              @click="handleOpenWorkspaceDir"
            >
              <PhFolderOpen class="size-4 shrink-0" aria-hidden="true" />
            </button>
            <button
              type="button"
              :class="[
                'cogx-hover cogx-hover--subtle flex items-center justify-center rounded-md text-sidebar-foreground disabled:cursor-not-allowed disabled:opacity-50',
                rail ? 'size-6' : 'h-8 w-full',
              ]"
              :title="t('workspacePage.closeAllPlugins')"
              :aria-label="t('workspacePage.closeAllPlugins')"
              :disabled="closingAll"
              @click="handleCloseAllPlugins"
            >
              <PhXCircle class="size-4 shrink-0" aria-hidden="true" />
            </button>
            <button
              type="button"
              :class="[
                'cogx-hover cogx-hover--subtle flex items-center justify-center rounded-md text-sidebar-foreground',
                rail ? 'size-6' : 'h-8 w-full',
              ]"
              :title="t('workspacePage.search')"
              :aria-label="t('workspacePage.search')"
              @click="searchOpen = true"
            >
              <PhMagnifyingGlass class="size-4 shrink-0" aria-hidden="true" />
            </button>
          </div>
        </div>
      </div>
    </template>
    <div class="relative flex min-h-0 flex-1 flex-col overflow-hidden bg-background">
      <Alert
        v-if="notice !== null"
        variant="destructive"
        class="shrink-0 rounded-none border-x-0 border-t-0 px-4 py-2"
      >
        <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
      </Alert>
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
  <WorkspaceSearchDialog
    :open="searchOpen"
    :client="client"
    :plugins="plugins"
    @update:open="(value: boolean) => (searchOpen = value)"
    @select-plugin="handleSearchSelectPlugin"
    @select-file="handleSearchSelectFile"
  />
</template>
