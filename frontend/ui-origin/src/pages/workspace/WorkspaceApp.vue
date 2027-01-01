<script setup lang="ts">
// 工作区主窗 Vue 外壳：两栏布局、左栏插件坞与文件列表、右侧由 Rust 驱动的标签页。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { WorkspaceTabView } from "@cogx/shared/types/WorkspaceTabView";
import type { HostClient } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { errorMessage } from "@cogx/ui-api";
import {
  PhArrowClockwise,
  PhArrowSquareIn,
  PhArrowSquareOut,
  PhFolderOpen,
  PhGear,
  PhMagnifyingGlass,
  PhSquaresFour,
  PhXCircle,
} from "@phosphor-icons/vue";
import { createWorkspaceStore } from "@src/data/workspace-store";
import { t } from "@src/i18n";
import { findPluginById, findPresetById } from "@src/ui/lookup";
import { pushPresetFocusId } from "@src/pages/workspace/active-view";
import {
  closeWorkspacePlugin,
  closeWorkspacePreset,
  openWorkshop,
  openWorkspacePlugin,
  openWorkspacePreset,
  openWorkspaceSettings,
  reopenWorkspacePresetSlot,
  runWorkspacePluginMode,
  runWorkspacePresetMode,
} from "@src/pages/workspace/workspace-actions";
import { createWorkspaceTabs } from "@src/pages/workspace/workspace-tabs";
import { useWorkspaceFileOpen } from "@src/ui/use-workspace-file-open";
import DockBar from "@src/components/DockBar.vue";
import DockContextMenu from "@src/components/DockContextMenu.vue";
import DockPresetContextMenu from "@src/components/DockPresetContextMenu.vue";
import HostShell from "@src/components/shell/HostShell.vue";
import ShellTabs from "@src/components/shell/ShellTabs.vue";
import SidebarSection from "@src/components/shell/SidebarSection.vue";
import type { ShellTab } from "@src/components/shell/types";
import { useSidebarPreference } from "@src/components/shell/useSidebarPreference";
import { useHotkeys } from "@src/ui/use-hotkeys";
import FileContextMenu from "@src/components/workspace/FileContextMenu.vue";
import WorkspaceExplorer from "@src/components/workspace/WorkspaceExplorer.vue";
import WorkspaceRail from "@src/components/workspace/WorkspaceRail.vue";
import WorkspaceSearchDialog from "@src/components/workspace/WorkspaceSearchDialog.vue";
import WorkspaceTabsContent from "@src/components/workspace/WorkspaceTabsContent.vue";
import { applyThemeLinksEvent } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
}>();

const store = createWorkspaceStore(props.client, props.workspaceId);
const { plugins, presets, launchers, dock: dockConfig, notice, ready } = store;
const tabsController = createWorkspaceTabs(props.client, props.workspaceId);
const { tabs, activeTabId } = tabsController;
const fileOpen = useWorkspaceFileOpen(props.client, props.workspaceId);
const sidebar = useSidebarPreference(props.client, "workspace", (message: string) => {
  notice.value = message;
});
const sidebarCollapsed = sidebar.collapsed;
const sidebarWidth = sidebar.width;
const opening = ref(false);
const searchOpen = ref(false);
const workspaceName = ref(props.workspaceId);
const dockCollapsed = ref(false);
const filesCollapsed = ref(false);
const explorerRef = ref<{
  refresh: () => Promise<void>;
  rootLoading: boolean;
  focus: () => void;
} | null>(null);

function pluginById(pluginId: string): PluginViewModel | null {
  return findPluginById(plugins.value, pluginId);
}

function presetById(presetId: string): PresetView | null {
  return findPresetById(presets.value, presetId);
}

function tabTitle(tab: WorkspaceTabView): string {
  if (tab.kind === "plugin") {
    return pluginById(tab.plugin_id ?? "")?.title ?? tab.title ?? "CogX";
  }
  if (tab.kind === "preset") {
    return presetById(tab.preset_id ?? "")?.name ?? tab.title ?? t("workspacePage.presetFallback");
  }
  return tab.title;
}

const shellTabs = computed<ShellTab[]>(() =>
  tabs.value.map((tab) => ({ id: tab.tab_id, title: tabTitle(tab), closable: true })),
);

const activeTab = computed<WorkspaceTabView | null>(() => {
  const id = activeTabId.value;
  if (id === null) {
    return null;
  }
  return tabs.value.find((tab) => tab.tab_id === id) ?? null;
});

const activePluginId = computed(() =>
  activeTab.value?.kind === "plugin" ? activeTab.value.plugin_id : null,
);
const activePresetId = computed(() =>
  activeTab.value?.kind === "preset" ? activeTab.value.preset_id : null,
);

// 侧栏分区布局：插件坞与文件列表按自身内容高度纵向展开，共用侧栏统一滚动条。

// 激活标签页：把请求交给 Rust，由 Rust 推送最新标签快照。
function activateTab(id: string): void {
  if (activeTabId.value === id) {
    return;
  }
  void tabsController.activate(id).catch(reportError);
}

// 统一把错误转成提示文本。
function reportError(error: unknown): void {
  notice.value = errorMessage(error);
}

async function saveDockItems(items: DockItem[]): Promise<void> {
  try {
    const result = await props.client.api.dock.save({
      workspace_id: props.workspaceId,
      dock: { ...dockConfig.value, items },
    });
    dockConfig.value = result;
  } catch (error) {
    reportError(error);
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

// 点击插件坞插件：以壁纸模式运行时不做任何事，其余交给 Rust 唤醒。
function selectPlugin(plugin: PluginViewModel): Promise<void> {
  if (plugin.running_mode === "wallpaper") {
    return Promise.resolve();
  }
  return runExclusive(async () => {
    if (!(await wakePlugin(plugin.plugin_id))) {
      return;
    }
    await store.refreshPlugins();
  });
}

// 点击插件坞程序启动器：直接启动对应软件。
async function handleSelectLauncher(launcher: LauncherView): Promise<void> {
  notice.value = null;
  try {
    await props.client.api.launcher.launch({ launcher_id: launcher.launcher_id });
  } catch (error) {
    reportError(error);
  }
}

// 点击插件坞预设：以壁纸模式运行时不做任何事，其余交给 Rust 打开或聚焦。
function selectPreset(preset: PresetView): Promise<void> {
  if (preset.running_place === "wallpaper") {
    return Promise.resolve();
  }
  return runExclusive(async () => {
    try {
      await openWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
    } catch (error) {
      reportError(error);
      return;
    }
    await store.refreshPresets();
  });
}

// 关闭标签页：插件/预设的生命周期由 Rust 同步收尾，前端只等待最新标签快照。
async function closeTab(id: string): Promise<void> {
  notice.value = null;
  try {
    await tabsController.close(id);
  } catch (error) {
    reportError(error);
  }
}

// 拖动标签调整顺序：仅内存排序，由 Rust 推送最新快照。
async function handleTabReorder(fromId: string, toId: string): Promise<void> {
  const ids = tabs.value.map((tab) => tab.tab_id);
  const fromIndex = ids.indexOf(fromId);
  const toIndex = ids.indexOf(toId);
  if (fromIndex < 0 || toIndex < 0 || fromIndex === toIndex) {
    return;
  }
  ids.splice(toIndex, 0, ...ids.splice(fromIndex, 1));
  notice.value = null;
  try {
    await tabsController.reorder(ids);
  } catch (error) {
    reportError(error);
  }
}

// 互斥执行一次操作后刷新指定数据；失败原因已由宿主通知窗反馈。
function runAndRefresh(
  action: () => Promise<unknown>,
  refresh: () => Promise<unknown>,
): Promise<void> {
  return runExclusive(async () => {
    try {
      await action();
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refresh();
  });
}

function reopenSlot(presetId: string, pluginId: string): Promise<void> {
  return runAndRefresh(
    () => reopenWorkspacePresetSlot(props.client.api, props.workspaceId, presetId, pluginId),
    () => Promise.all([store.refreshPresets(), store.refreshPlugins()]),
  );
}

function openPluginForReason(pluginId: string): Promise<void> {
  return runAndRefresh(
    () => wakePlugin(pluginId),
    () => store.refreshPlugins(),
  );
}

function openFile(path: string): void {
  notice.value = null;
  void tabsController.openFile(path).catch(reportError);
}

// 取指定标签页对应的文件相对路径；非文件标签返回 null。
function fileTabPath(tabId: string): string | null {
  const tab = tabs.value.find((item) => item.tab_id === tabId);
  if (tab === undefined || tab.kind !== "file" || tab.path === null) {
    return null;
  }
  return tab.path;
}

// 取指定标签页对应的插件模型；非插件标签返回 null。
function pluginTab(tabId: string): PluginViewModel | null {
  const tab = tabs.value.find((item) => item.tab_id === tabId);
  if (tab === undefined || tab.kind !== "plugin" || tab.plugin_id === null) {
    return null;
  }
  return pluginById(tab.plugin_id);
}

// 取指定标签页对应的分屏预设；非预设标签返回 null。
function presetTab(tabId: string): PresetView | null {
  const tab = tabs.value.find((item) => item.tab_id === tabId);
  if (tab === undefined || tab.kind !== "preset" || tab.preset_id === null) {
    return null;
  }
  return presetById(tab.preset_id);
}

// 用指定启动器打开文件。
function openFileWith(path: string, launcherId: string): void {
  notice.value = null;
  void fileOpen.openWith(path, launcherId).catch(reportError);
}

// 用系统默认程序打开文件。
function openFileWithSystem(path: string): void {
  notice.value = null;
  void fileOpen.openWithSystem(path).catch(reportError);
}

// 在系统文件管理器中显示并选中文件。
function revealFile(path: string): void {
  notice.value = null;
  void fileOpen.reveal(path).catch(reportError);
}

// 在独立预览窗口打开文件。
function openFileInWindow(path: string): void {
  notice.value = null;
  void fileOpen.openWindow(path).catch(reportError);
}

// 跳转到 CogX 工坊首页。
function handleOpenWorkshop(): void {
  notice.value = null;
  void openWorkshop(props.client.api).catch(reportError);
}

function chooseDockPlugin(plugin: PluginViewModel, closeOverlay: () => void): void {
  closeOverlay();
  void selectPlugin(plugin);
}

// 插件坞右键菜单：打开独立插件详情窗口。
function handleOpenPluginDetail(plugin: PluginViewModel): void {
  void props.client.api.view
    .open_detail({
      workspace_id: props.workspaceId,
      kind: "plugin",
      target_id: plugin.plugin_id,
      title: plugin.title,
    })
    .catch(reportError);
}

// 插件坞右键菜单：以指定模式运行插件；wallpaper 走全局槽位轮转。
function handleRunPluginMode(
  plugin: PluginViewModel,
  mode: "dock" | "solo" | "wallpaper",
): Promise<void> {
  return runExclusive(async () => {
    notice.value = null;
    try {
      await runWorkspacePluginMode(props.client.api, props.workspaceId, plugin, mode);
    } catch (error) {
      reportError(error);
      return;
    }
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  });
}

// 插件坞右键菜单：停止正在运行的插件实例。
function handleStopPlugin(plugin: PluginViewModel): Promise<void> {
  return runExclusive(async () => {
    notice.value = null;
    try {
      await closeWorkspacePlugin(props.client.api, props.workspaceId, plugin.plugin_id);
    } catch (error) {
      reportError(error);
      return;
    }
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  });
}

// 分屏预设右键菜单：打开独立分屏预设详情窗口。
function handleOpenPresetDetail(preset: PresetView): void {
  void props.client.api.view
    .open_detail({
      workspace_id: props.workspaceId,
      kind: "preset",
      target_id: preset.preset_id,
      title: preset.name,
    })
    .catch(reportError);
}

// 分屏预设右键菜单：以指定模式运行分屏预设。
function handleRunPresetMode(
  preset: PresetView,
  mode: "dock" | "solo" | "wallpaper",
): Promise<void> {
  return runExclusive(async () => {
    notice.value = null;
    try {
      await runWorkspacePresetMode(props.client.api, props.workspaceId, preset, mode);
    } catch (error) {
      reportError(error);
      return;
    }
    await Promise.all([store.refreshPresets(), store.refreshPlugins()]);
  });
}

// 分屏预设右键菜单：停止分屏预设及其槽位实例。
function handleStopPreset(preset: PresetView): Promise<void> {
  return runExclusive(async () => {
    notice.value = null;
    try {
      await closeWorkspacePreset(props.client.api, props.workspaceId, preset.preset_id);
    } catch (error) {
      reportError(error);
      return;
    }
    await Promise.all([store.refreshPresets(), store.refreshPlugins()]);
  });
}

// 左下角设置入口：打开控制中心该工作区设置页。
function handleOpenWorkspaceSettings(): void {
  void openWorkspaceSettings(props.client.api, props.workspaceId).catch(reportError);
}

// 在系统文件管理器中打开当前工作区目录。
function handleOpenWorkspaceDir(): void {
  void props.client.api.workspace.open_dir({ workspace_id: props.workspaceId }).catch(reportError);
}

// 底部关闭按钮：关闭全部标签（包括文件预览），插件与预设由 Rust 同步收尾。
async function handleCloseAllTabs(): Promise<void> {
  notice.value = null;
  try {
    await tabsController.closeAll();
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  } catch (error) {
    reportError(error);
  }
}

// 切换插件坞停靠形态：保存 detached 后由 Rust 创建或收回独立 Dock 窗口并同步配置。
async function setDockDetached(detached: boolean): Promise<void> {
  notice.value = null;
  try {
    const result = await props.client.api.dock.save({
      workspace_id: props.workspaceId,
      dock: { ...dockConfig.value, detached },
    });
    dockConfig.value = result;
  } catch (error) {
    reportError(error);
  }
}

function handleSearchSelectPlugin(plugin: PluginViewModel): void {
  searchOpen.value = false;
  void selectPlugin(plugin);
}

function handleSearchSelectFile(path: string, _name: string): void {
  searchOpen.value = false;
  openFile(path);
}

function chooseDockPreset(preset: PresetView, closeOverlay: () => void): void {
  closeOverlay();
  void selectPreset(preset);
}

function chooseFile(path: string, _name: string, closeOverlay: () => void): void {
  closeOverlay();
  openFile(path);
}

function handleSidebarCollapsed(next: boolean): void {
  sidebar.setCollapsed(next);
}

// 左下角快捷入口按钮：统一方形点击区域，hover 玻璃效果也是方形。
function quickActionClass(disabled = false): string {
  const base =
    "cogx-hover cogx-hover--subtle flex size-8 items-center justify-center rounded-md text-sidebar-foreground";
  return disabled ? `${base} disabled:cursor-not-allowed disabled:opacity-50` : base;
}

// 触发文件列表刷新；刷新按钮挂在文件列表分区标题栏右侧。
function refreshExplorer(): void {
  void explorerRef.value?.refresh();
}

// 预设聚焦推送到达后刷新预设数据；标签打开与激活已由 Rust 完成。
async function focusPresetTab(_presetId: string): Promise<void> {
  await store.refreshPresets();
}

// 应用内快捷键：标签切换/关闭、侧栏开关、聚焦文件列表与工作区搜索。
useHotkeys(props.client, {
  "workspace.tab.next": () => {
    const list = tabs.value;
    if (list.length === 0) {
      return;
    }
    const index = list.findIndex((tab) => tab.tab_id === activeTabId.value);
    const next = list[(index + 1) % list.length];
    if (next !== undefined && next.tab_id !== activeTabId.value) {
      activateTab(next.tab_id);
    }
  },
  "workspace.tab.previous": () => {
    const list = tabs.value;
    if (list.length === 0) {
      return;
    }
    const index = list.findIndex((tab) => tab.tab_id === activeTabId.value);
    const previous = list[(index - 1 + list.length) % list.length];
    if (previous !== undefined && previous.tab_id !== activeTabId.value) {
      activateTab(previous.tab_id);
    }
  },
  "workspace.tab.close": () => {
    const active = activeTabId.value;
    if (active !== null) {
      void tabsController.close(active).catch(reportError);
    }
  },
  "workspace.sidebar.toggle": () => {
    handleSidebarCollapsed(!sidebarCollapsed.value);
  },
  "workspace.files.focus": () => {
    explorerRef.value?.focus();
  },
  "workspace.search.open": () => {
    searchOpen.value = true;
  },
});

props.client.onPush("language.changed", () => {
  notice.value = null;
});
props.client.onPush("theme.links_changed", (data) => {
  applyThemeLinksEvent(data);
});
props.client.onPush("view.focus_preset", (data) => {
  const presetId = pushPresetFocusId(data, props.workspaceId);
  if (presetId !== null) {
    void focusPresetTab(presetId);
  }
});

onMounted(() => {
  void sidebar.load();
  void tabsController.load().catch(reportError);
  void fileOpen.load().catch(reportError);
  void props.client.api.workspace
    .get({ workspace_id: props.workspaceId })
    .then((result) => {
      workspaceName.value = result.name;
    })
    .catch(() => {
      // 读取工作区名称失败时保留短 ID 作为标题。
    });
});

onBeforeUnmount(() => {
  store.dispose();
});
</script>

<template>
  <HostShell
    block="cogx-workspace-app"
    data-cogx-workspace-window
    :client="client"
    :collapsed="sidebarCollapsed"
    :title="workspaceName"
    :sidebar-width="sidebarWidth"
    @update:collapsed="handleSidebarCollapsed"
    @update:sidebar-width="sidebar.setWidth"
    @sidebar-resize-end="sidebar.saveWidth"
  >
    <template #tabs>
      <ShellTabs
        :tabs="shellTabs"
        :active-id="activeTabId"
        reorderable
        @select="activateTab"
        @close="closeTab"
        @reorder="handleTabReorder"
      >
        <template #tab-menu="{ tab }">
          <FileContextMenu
            v-if="fileTabPath(tab.id) !== null"
            :openers="fileOpen.openersFor(fileTabPath(tab.id) ?? '')"
            @open-with="(launcherId: string) => openFileWith(fileTabPath(tab.id) ?? '', launcherId)"
            @open-system="openFileWithSystem(fileTabPath(tab.id) ?? '')"
            @reveal="revealFile(fileTabPath(tab.id) ?? '')"
            @open-window="openFileInWindow(fileTabPath(tab.id) ?? '')"
          />
          <DockContextMenu
            v-else-if="pluginTab(tab.id) !== null"
            :plugin="pluginTab(tab.id) as PluginViewModel"
            @detail="handleOpenPluginDetail(pluginTab(tab.id) as PluginViewModel)"
            @run-mode="(mode) => handleRunPluginMode(pluginTab(tab.id) as PluginViewModel, mode)"
            @stop-plugin="handleStopPlugin(pluginTab(tab.id) as PluginViewModel)"
          />
          <DockPresetContextMenu
            v-else-if="presetTab(tab.id) !== null"
            :preset="presetTab(tab.id) as PresetView"
            @detail="handleOpenPresetDetail(presetTab(tab.id) as PresetView)"
            @run-mode="(mode) => handleRunPresetMode(presetTab(tab.id) as PresetView, mode)"
            @stop-preset="handleStopPreset(presetTab(tab.id) as PresetView)"
          />
        </template>
      </ShellTabs>
    </template>
    <template #sidebar="{ rail, closeOverlay }">
      <div
        class="cogx-workspace-app__sidebar flex h-full min-h-0 flex-col overflow-hidden"
        data-cogx-workspace-sidebar
      >
        <WorkspaceRail
          v-if="rail"
          :client="client"
          :workspace-id="workspaceId"
          :plugins="plugins"
          :presets="presets"
          :launchers="launchers"
          :dock="dockConfig"
          :active-plugin-id="activePluginId"
          :active-preset-id="activePresetId"
          :dock-detached="dockConfig.detached"
          :ready="ready"
          :openers-for="fileOpen.openersFor"
          :directory-openers="fileOpen.directoryOpeners()"
          @select-plugin="(plugin: PluginViewModel) => chooseDockPlugin(plugin, closeOverlay)"
          @select-preset="(preset: PresetView) => chooseDockPreset(preset, closeOverlay)"
          @select-launcher="handleSelectLauncher"
          @reorder="saveDockItems"
          @open-plugin-detail="handleOpenPluginDetail"
          @run-plugin-mode="handleRunPluginMode"
          @stop-plugin="handleStopPlugin"
          @open-preset-detail="handleOpenPresetDetail"
          @run-preset-mode="handleRunPresetMode"
          @stop-preset="handleStopPreset"
          @open-file="(path: string, name: string) => chooseFile(path, name, closeOverlay)"
          @open-with="openFileWith"
          @open-system="openFileWithSystem"
          @reveal="revealFile"
          @open-window="openFileInWindow"
          @discover="handleOpenWorkshop"
          @attach-dock="setDockDetached(false)"
        />
        <!-- 展开态：插件坞与文件列表按自身内容高度纵向展开，共用侧栏统一滚动条，标题栏吸顶。 -->
        <div
          v-else
          class="cogx-workspace-app__sidebar-body flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto"
        >
          <SidebarSection
            :title="t('workspaceDock.title')"
            :icon="PhSquaresFour"
            :collapsed="dockCollapsed"
            :collapsible="!dockConfig.detached"
            class="cogx-workspace-app__dock-section"
            @toggle="dockCollapsed = !dockCollapsed"
          >
            <template #actions>
              <button
                v-if="!dockConfig.detached"
                type="button"
                class="cogx-workspace-app__dock-detach-button cogx-hover cogx-hover--subtle flex size-5 items-center justify-center rounded text-muted-foreground"
                :title="t('workspaceDock.detach')"
                :aria-label="t('workspaceDock.detach')"
                @click.stop="setDockDetached(true)"
              >
                <PhArrowSquareOut class="size-3.5" aria-hidden="true" />
              </button>
              <button
                v-else
                type="button"
                class="cogx-workspace-app__dock-attach-button cogx-hover cogx-hover--subtle flex size-5 items-center justify-center rounded text-muted-foreground"
                :title="t('workspaceDock.attach')"
                :aria-label="t('workspaceDock.attach')"
                @click.stop="setDockDetached(false)"
              >
                <PhArrowSquareIn class="size-3.5" aria-hidden="true" />
              </button>
            </template>
            <DockBar
              v-if="!dockConfig.detached"
              :plugins="plugins"
              :presets="presets"
              :launchers="launchers"
              :dock="dockConfig"
              :active-plugin-id="activePluginId"
              :active-preset-id="activePresetId"
              :ready="ready"
              @select-plugin="(plugin: PluginViewModel) => chooseDockPlugin(plugin, closeOverlay)"
              @select-preset="(preset: PresetView) => chooseDockPreset(preset, closeOverlay)"
              @select-launcher="handleSelectLauncher"
              @reorder="saveDockItems"
              @open-plugin-detail="handleOpenPluginDetail"
              @run-plugin-mode="handleRunPluginMode"
              @stop-plugin="handleStopPlugin"
              @open-preset-detail="handleOpenPresetDetail"
              @run-preset-mode="handleRunPresetMode"
              @stop-preset="handleStopPreset"
              @discover="handleOpenWorkshop"
            />
          </SidebarSection>
          <SidebarSection
            :title="t('workspaceExplorer.title')"
            :icon="PhFolderOpen"
            :collapsed="filesCollapsed"
            class="cogx-workspace-app__files-section"
            @toggle="filesCollapsed = !filesCollapsed"
          >
            <template #actions>
              <button
                type="button"
                class="cogx-workspace-app__explorer-refresh-button cogx-hover cogx-hover--subtle flex size-5 items-center justify-center rounded text-muted-foreground"
                :title="t('workspaceExplorer.refresh')"
                :aria-label="t('workspaceExplorer.refresh')"
                @click.stop="refreshExplorer"
              >
                <PhArrowClockwise
                  class="size-3.5"
                  :class="{ 'animate-spin': explorerRef?.rootLoading === true }"
                  aria-hidden="true"
                />
              </button>
            </template>
            <WorkspaceExplorer
              ref="explorerRef"
              :client="client"
              :workspace-id="workspaceId"
              :openers-for="fileOpen.openersFor"
              :directory-openers="fileOpen.directoryOpeners()"
              @open-file="(path: string, name: string) => chooseFile(path, name, closeOverlay)"
              @open-with="openFileWith"
              @open-system="openFileWithSystem"
              @reveal="revealFile"
              @open-window="openFileInWindow"
            />
          </SidebarSection>
        </div>
        <div class="cogx-workspace-app__sidebar-footer shrink-0 border-t border-sidebar-border p-2">
          <div
            class="cogx-workspace-app__sidebar-footer-actions"
            :class="rail ? 'flex justify-center' : 'flex items-center justify-between gap-1'"
          >
            <button
              type="button"
              class="cogx-workspace-app__settings-button"
              :class="quickActionClass()"
              :title="t('workspacePage.openSettings')"
              :aria-label="t('workspacePage.openSettings')"
              @click="handleOpenWorkspaceSettings"
            >
              <PhGear class="size-4 shrink-0" aria-hidden="true" />
            </button>
            <template v-if="!rail">
              <button
                type="button"
                class="cogx-workspace-app__open-dir-button"
                :class="quickActionClass()"
                :title="t('workspacePage.openWorkspaceDir')"
                :aria-label="t('workspacePage.openWorkspaceDir')"
                @click="handleOpenWorkspaceDir"
              >
                <PhFolderOpen class="size-4 shrink-0" aria-hidden="true" />
              </button>
              <button
                type="button"
                class="cogx-workspace-app__close-all-button"
                :class="quickActionClass()"
                :title="t('workspacePage.closeAllTabs')"
                :aria-label="t('workspacePage.closeAllTabs')"
                @click="handleCloseAllTabs"
              >
                <PhXCircle class="size-4 shrink-0" aria-hidden="true" />
              </button>
              <button
                type="button"
                class="cogx-workspace-app__search-button"
                :class="quickActionClass()"
                :title="t('workspacePage.search')"
                :aria-label="t('workspacePage.search')"
                @click="searchOpen = true"
              >
                <PhMagnifyingGlass class="size-4 shrink-0" aria-hidden="true" />
              </button>
            </template>
          </div>
        </div>
      </div>
    </template>
    <div
      class="cogx-workspace-app__content relative flex min-h-0 flex-1 flex-col overflow-hidden bg-background"
      data-cogx-workspace-content
    >
      <div
        v-if="notice !== null"
        class="cogx-workspace-app__toast fixed bottom-4 right-4 z-[200] max-w-sm rounded-md border border-destructive/40 bg-destructive px-3 py-2 text-xs text-destructive-foreground shadow-lg"
      >
        {{ notice }}
      </div>
      <WorkspaceTabsContent
        :client="client"
        :workspace-id="workspaceId"
        :ready="ready"
        :tabs="tabs"
        :active-tab-id="activeTabId"
        :plugins="plugins"
        :presets="presets"
        @open-plugin="openPluginForReason"
        @reopen-slot="(presetId: string, pluginId: string) => reopenSlot(presetId, pluginId)"
        @error="reportError"
      />
    </div>
  </HostShell>
  <WorkspaceSearchDialog
    :open="searchOpen"
    :client="client"
    :workspace-id="workspaceId"
    :plugins="plugins"
    @update:open="(value: boolean) => (searchOpen = value)"
    @select-plugin="handleSearchSelectPlugin"
    @select-file="handleSearchSelectFile"
  />
</template>
