// 控制中心前端状态仓库：基于 ref() 的轻量共享状态，不使用 Pinia。
// 读数据统一收口在这里（工作区、插件、运行实例、预设、程序坞、主题、设置、挂载源），
// 页面只订阅这里的响应式数据；写操作由各页面调用宿主 API 后触发仓库刷新。

import { computed, ref, watch } from "vue";
import type { ComputedRef, Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import type { HostClient } from "@cogx/ui-api";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { errorMessage } from "@cogx/ui-api";
import { createHostEventCenter } from "@src/data/events";
import type { HostEventCenter } from "@src/data/events";
import { showToast } from "@src/control/toast";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

export type DomainKey = "global" | "workshop" | "workspace";

/// 工坊占位页标题对应的翻译键。
const WORKSHOP_TITLE_KEYS: Record<string, string> = {
  online: "workshopPlaceholder.onlineTitle",
  collections: "workshopPlaceholder.collectionsTitle",
  templates: "workshopPlaceholder.templatesTitle",
};

/// 取工坊占位页标题的翻译键；未登记返回空实现标记。
export function workshopTitleKey(menuId: string): string {
  return WORKSHOP_TITLE_KEYS[menuId] ?? "shell.placeholderTitle";
}

/// 控制中心插件面板定位请求：来自 openUrl 的 settings/open。
export interface PluginSettingsFocus {
  workspace_id: string;
  plugin_id: string;
  panel: string;
  nonce: number;
}

/// 控制中心标签：同一域内一个菜单对应一个标签。
export interface ControlTab {
  menu: string;
}

/// 单个域/工作区上下文的标签组。
interface ContextTabs {
  tabs: ControlTab[];
  activeMenu: string | null;
}

/// 控制中心路由与数据状态：当前全域菜单、页面标签、工作区选择与共享数据切片。
export interface ControlStore {
  client: HostClient;
  workspaces: Ref<WorkspaceView[]>;
  selectedWorkspaceId: Ref<string | null>;
  domain: Ref<DomainKey>;
  activeMenu: Ref<string>;
  tabs: Ref<ControlTab[]>;
  focusWorkspaceAdd: Ref<number>;
  settingsFocus: Ref<PluginSettingsFocus | null>;
  selectedWorkspace: ComputedRef<WorkspaceView | null>;
  plugins: Ref<PluginViewModel[]>;
  running: Ref<RunningPluginView[]>;
  presets: Ref<PresetView[]>;
  dock: Ref<DockConfig>;
  themes: Ref<ThemeView[]>;
  themeBasePreview: Ref<ThemePreviewView | null>;
  globalThemes: Ref<ThemeView[]>;
  globalThemeBasePreview: Ref<ThemePreviewView | null>;
  settings: Ref<GlobalSettings | null>;
  uis: Ref<UiView[]>;
  mountSources: Ref<MountSourceView[]>;
  events: HostEventCenter;
  getDraft(key: string): string | undefined;
  setDraft(key: string, value: string): void;
  refreshWorkspaces(preferredId?: string | null): Promise<void>;
  refreshWorkspaceData(): Promise<void>;
  refreshPlugins(): Promise<void>;
  refreshRunning(): Promise<void>;
  refreshPresets(): Promise<void>;
  refreshDock(): Promise<void>;
  refreshThemes(): Promise<void>;
  refreshGlobalThemes(): Promise<void>;
  refreshSettings(): Promise<void>;
  refreshUis(): Promise<void>;
  refreshMountSources(): Promise<void>;
  setNotice(message: string | null): void;
  selectMenu(menu: string): void;
  closeTab(menu: string): void;
  reorderTabs(orderedMenus: string[]): void;
  switchDomain(domain: DomainKey, workspaceId?: string | null, menu?: string): void;
  openGlobalMenu(menu: string): void;
  openWorkspaceDomain(workspaceId: string, menu?: string): void;
  addWorkspace(): void;
  dispose(): void;
}

const EMPTY_DOCK: DockConfig = { detached: false, edge: "left", items: [], hidden: [] };

// 创建控制中心共享状态。
export function createControlStore(client: HostClient): ControlStore {
  const { api } = client;
  const workspaces = ref<WorkspaceView[]>([]);
  const selectedWorkspaceId = ref<string | null>(null);
  const domain = ref<DomainKey>("global");
  const activeMenu = ref<string>("");
  const tabs = ref<ControlTab[]>([]);
  const focusWorkspaceAdd = ref(0);
  const settingsFocus = ref<PluginSettingsFocus | null>(null);
  const plugins = ref<PluginViewModel[]>([]);
  const running = ref<RunningPluginView[]>([]);
  const presets = ref<PresetView[]>([]);
  const dock = ref<DockConfig>(EMPTY_DOCK);
  const themes = ref<ThemeView[]>([]);
  const themeBasePreview = ref<ThemePreviewView | null>(null);
  const globalThemes = ref<ThemeView[]>([]);
  const globalThemeBasePreview = ref<ThemePreviewView | null>(null);
  const settings = ref<GlobalSettings | null>(null);
  const uis = ref<UiView[]>([]);
  const mountSources = ref<MountSourceView[]>([]);
  const drafts = new Map<string, string>();
  const tabGroups = new Map<string, ContextTabs>();
  const events = createHostEventCenter(client);
  const pendingRefreshes = new Set<string>();
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;

  const selectedWorkspace = computed<WorkspaceView | null>(() => {
    const id = selectedWorkspaceId.value;
    if (id === null) {
      return null;
    }
    for (const workspace of workspaces.value) {
      if (workspace.workspace_id === id) {
        return workspace;
      }
    }
    return null;
  });

  function setNotice(message: string | null): void {
    if (message !== null && message.length > 0) {
      showToast(message, "error");
    }
  }

  function getDraft(key: string): string | undefined {
    return drafts.get(key);
  }

  function setDraft(key: string, value: string): void {
    if (value.length === 0) {
      drafts.delete(key);
      return;
    }
    drafts.set(key, value);
  }

  // 未打开的工作区只有静态插件列表可读；运行实例、授权与占用接口会返回 NOT_FOUND。
  function workspaceIsOpen(): boolean {
    return selectedWorkspace.value?.open === true;
  }

  async function refreshPlugins(): Promise<void> {
    const workspaceId = selectedWorkspaceId.value;
    if (workspaceId === null || !workspaceIsOpen()) {
      plugins.value = [];
      return;
    }
    try {
      const models = await loadPluginModels(api, workspaceId, {
        includeRuntime: true,
        includePermissions: true,
        includeUsage: true,
      });
      if (selectedWorkspaceId.value === workspaceId) {
        plugins.value = models;
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshRunning(): Promise<void> {
    const workspaceId = selectedWorkspaceId.value;
    if (workspaceId === null || !workspaceIsOpen()) {
      running.value = [];
      return;
    }
    try {
      const result = await api.plugin.runtime.list({ workspace_id: workspaceId });
      if (selectedWorkspaceId.value === workspaceId) {
        running.value = result.instances;
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshPresets(): Promise<void> {
    const workspaceId = selectedWorkspaceId.value;
    if (workspaceId === null || !workspaceIsOpen()) {
      presets.value = [];
      return;
    }
    try {
      const result = await api.preset.list({ workspace_id: workspaceId });
      if (selectedWorkspaceId.value === workspaceId) {
        presets.value = result.presets;
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshDock(): Promise<void> {
    const workspaceId = selectedWorkspaceId.value;
    if (workspaceId === null || !workspaceIsOpen()) {
      dock.value = EMPTY_DOCK;
      return;
    }
    try {
      const result = await api.dock.get({ workspace_id: workspaceId });
      if (selectedWorkspaceId.value === workspaceId) {
        dock.value = result.dock;
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshThemes(): Promise<void> {
    const workspaceId = selectedWorkspaceId.value;
    if (workspaceId === null) {
      themes.value = [];
      themeBasePreview.value = null;
      return;
    }
    try {
      const result = await api.theme.list({ workspace_id: workspaceId });
      if (selectedWorkspaceId.value === workspaceId) {
        themes.value = result.themes;
        themeBasePreview.value = result.base_preview;
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshGlobalThemes(): Promise<void> {
    try {
      const result = await api.theme.list({});
      globalThemes.value = result.themes;
      globalThemeBasePreview.value = result.base_preview;
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshSettings(): Promise<void> {
    try {
      const result = await api.settings.get();
      settings.value = result.settings;
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshUis(): Promise<void> {
    try {
      const result = await api.ui.list();
      uis.value = result.uis;
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshMountSources(): Promise<void> {
    try {
      const result = await api.source.mount.list();
      mountSources.value = result.sources;
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshWorkspaceData(): Promise<void> {
    if (selectedWorkspaceId.value === null) {
      plugins.value = [];
      running.value = [];
      presets.value = [];
      dock.value = EMPTY_DOCK;
      themes.value = [];
      themeBasePreview.value = null;
      return;
    }
    await Promise.all([
      refreshPlugins(),
      refreshRunning(),
      refreshPresets(),
      refreshDock(),
      refreshThemes(),
    ]);
  }

  // 把同一批推送里需要刷新的数据切片合并成一次批量请求；先刷工作区列表再刷工作区数据。
  function scheduleRefresh(...keys: string[]): void {
    for (const key of keys) {
      pendingRefreshes.add(key);
    }
    if (refreshTimer !== null) {
      return;
    }
    refreshTimer = globalThis.setTimeout(() => {
      refreshTimer = null;
      const keysNow = Array.from(pendingRefreshes);
      pendingRefreshes.clear();
      void runScheduledRefreshes(keysNow);
    }, 50);
  }

  async function runScheduledRefreshes(keys: string[]): Promise<void> {
    if (keys.includes("workspaces")) {
      await refreshWorkspaces(selectedWorkspaceId.value);
    }
    const tasks: Array<Promise<void>> = [];
    for (const key of keys) {
      if (key === "plugins") {
        tasks.push(refreshPlugins());
      } else if (key === "running") {
        tasks.push(refreshRunning());
      } else if (key === "presets") {
        tasks.push(refreshPresets());
      } else if (key === "dock") {
        tasks.push(refreshDock());
      } else if (key === "themes") {
        tasks.push(refreshThemes());
      } else if (key === "globalThemes") {
        tasks.push(refreshGlobalThemes());
      } else if (key === "settings") {
        tasks.push(refreshSettings());
      }
    }
    await Promise.all(tasks);
  }

  // 统一订阅宿主推送：数据刷新全部收口到仓库，页面不再各自注册底层推送。
  events.subscribe("workspaces-changed", () => {
    scheduleRefresh("workspaces", "plugins", "running", "presets", "dock");
  });
  events.subscribe("plugins-changed", () => {
    scheduleRefresh("plugins", "running", "presets");
  });
  events.subscribe("presets-changed", () => {
    scheduleRefresh("plugins", "running", "presets");
  });
  events.subscribe("dock-changed", () => {
    scheduleRefresh("dock");
  });
  events.subscribe("permissions-changed", () => {
    scheduleRefresh("plugins");
  });
  events.subscribe("theme-changed", () => {
    scheduleRefresh("themes", "globalThemes", "settings");
  });
  events.subscribe("language-changed", () => {
    scheduleRefresh("settings", "workspaces");
  });
  events.subscribe("developer-mode-changed", () => {
    scheduleRefresh("settings");
  });

  // 当前域与工作区对应的标签组键；不同域/工作区互不串标签。
  function contextKey(): string {
    if (domain.value === "workspace") {
      return `workspace:${selectedWorkspaceId.value ?? ""}`;
    }
    return domain.value;
  }

  // 当前域的默认菜单；工作区域未选工作区时返回 null。
  function defaultMenu(): string | null {
    if (domain.value === "global") {
      return "workspaces";
    }
    if (domain.value === "workshop") {
      return "mount";
    }
    if (selectedWorkspaceId.value === null) {
      return null;
    }
    return "prefs";
  }

  function ensureGroup(): ContextTabs {
    const key = contextKey();
    let group = tabGroups.get(key);
    if (group === undefined) {
      group = { tabs: [], activeMenu: null };
      tabGroups.set(key, group);
    }
    return group;
  }

  // 把当前标签组同步到响应式引用；激活项失效时回落到首个标签。
  function syncActive(): void {
    const group = ensureGroup();
    tabs.value = group.tabs.map((tab) => ({ menu: tab.menu }));
    if (group.tabs.length === 0) {
      group.activeMenu = null;
      activeMenu.value = "";
      return;
    }
    const exists = group.tabs.some((tab) => tab.menu === group.activeMenu);
    if (!exists) {
      group.activeMenu = group.tabs[0]?.menu ?? null;
    }
    activeMenu.value = group.activeMenu ?? "";
  }

  // 上下文切换后载入对应标签组；空组自动打开该域默认页面标签。
  function syncContext(): void {
    const group = ensureGroup();
    if (group.tabs.length === 0) {
      const menu = defaultMenu();
      if (menu !== null) {
        group.tabs.push({ menu });
        group.activeMenu = menu;
      }
    }
    syncActive();
  }

  function selectMenu(menu: string): void {
    // 工作区域没有选中工作区时页面无法解析，不创建空标签。
    if (domain.value === "workspace" && selectedWorkspaceId.value === null) {
      return;
    }
    const group = ensureGroup();
    if (!group.tabs.some((tab) => tab.menu === menu)) {
      group.tabs.push({ menu });
    }
    group.activeMenu = menu;
    syncActive();
  }

  function closeTab(menu: string): void {
    const group = ensureGroup();
    const index = group.tabs.findIndex((tab) => tab.menu === menu);
    if (index < 0) {
      return;
    }
    group.tabs.splice(index, 1);
    if (group.activeMenu === menu) {
      const next = group.tabs[index] ?? group.tabs[index - 1] ?? null;
      group.activeMenu = next?.menu ?? null;
    }
    syncActive();
  }

  function reorderTabs(orderedMenus: string[]): void {
    const group = ensureGroup();
    const ordered: ControlTab[] = [];
    for (const menu of orderedMenus) {
      const tab = group.tabs.find((item) => item.menu === menu);
      if (tab !== undefined) {
        ordered.push(tab);
      }
    }
    for (const tab of group.tabs) {
      if (!ordered.includes(tab)) {
        ordered.push(tab);
      }
    }
    group.tabs = ordered;
    syncActive();
  }

  function switchDomain(next: DomainKey, workspaceId?: string | null, menu?: string): void {
    domain.value = next;
    if (workspaceId !== undefined) {
      selectedWorkspaceId.value = workspaceId;
    }
    if (menu !== undefined) {
      selectMenu(menu);
      return;
    }
    syncContext();
  }

  function openGlobalMenu(menu: string): void {
    domain.value = "global";
    selectMenu(menu);
  }

  function openWorkspaceDomain(workspaceId: string, menu = "prefs"): void {
    selectedWorkspaceId.value = workspaceId;
    domain.value = "workspace";
    selectMenu(menu);
  }

  function addWorkspace(): void {
    domain.value = "global";
    selectMenu("workspaces");
    focusWorkspaceAdd.value += 1;
  }

  async function refreshWorkspaces(preferredId?: string | null): Promise<void> {
    try {
      const result = await api.workspace.list();
      workspaces.value = result.workspaces;
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    const wanted = preferredId === undefined ? selectedWorkspaceId.value : preferredId;
    const exists = wanted !== null && workspaces.value.some((item) => item.workspace_id === wanted);
    if (exists) {
      selectedWorkspaceId.value = wanted;
    } else if (workspaces.value.length > 0) {
      selectedWorkspaceId.value = workspaces.value[0]?.workspace_id ?? null;
    } else {
      selectedWorkspaceId.value = null;
    }
    if (domain.value === "workspace") {
      syncContext();
    }
  }

  // 进入工作区域、切换工作区或工作区开关状态变化时统一刷新该工作区的数据切片。
  watch(
    [domain, selectedWorkspaceId, () => selectedWorkspace.value?.open ?? false],
    ([nextDomain, nextWorkspaceId]) => {
      if (nextDomain === "workspace" && nextWorkspaceId !== null) {
        void refreshWorkspaceData();
      }
    },
    { immediate: true },
  );

  function dispose(): void {
    if (refreshTimer !== null) {
      globalThis.clearTimeout(refreshTimer);
      refreshTimer = null;
    }
    pendingRefreshes.clear();
    events.dispose();
  }

  syncContext();

  return {
    client,
    workspaces,
    selectedWorkspaceId,
    domain,
    activeMenu,
    tabs,
    focusWorkspaceAdd,
    settingsFocus,
    selectedWorkspace,
    plugins,
    running,
    presets,
    dock,
    themes,
    themeBasePreview,
    globalThemes,
    globalThemeBasePreview,
    settings,
    uis,
    mountSources,
    events,
    getDraft,
    setDraft,
    refreshWorkspaces,
    refreshWorkspaceData,
    refreshPlugins,
    refreshRunning,
    refreshPresets,
    refreshDock,
    refreshThemes,
    refreshGlobalThemes,
    refreshSettings,
    refreshUis,
    refreshMountSources,
    setNotice,
    selectMenu,
    closeTab,
    reorderTabs,
    switchDomain,
    openGlobalMenu,
    openWorkspaceDomain,
    addWorkspace,
    dispose,
  };
}
