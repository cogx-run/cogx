// 控制中心前端状态：基于 ref() 的轻量共享状态，不使用 Pinia。

import { computed, ref } from "vue";
import type { ComputedRef, Ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { errorMessage } from "@cogx/ui-api";
import { createHostEventCenter } from "@src/control/events";
import type { HostEventCenter } from "@src/control/events";
import { showToast } from "@src/control/toast";

export type DomainKey = "global" | "workshop" | "workspace";

export interface MenuItem {
  id: string;
  labelKey: string;
}

export const GLOBAL_MENUS: MenuItem[] = [
  { id: "workspaces", labelKey: "menu.workspaces" },
  { id: "appearance", labelKey: "menu.appearance" },
  { id: "startup", labelKey: "menu.startup" },
  { id: "exit", labelKey: "menu.exit" },
  { id: "system", labelKey: "menu.system" },
  { id: "language", labelKey: "menu.language" },
  { id: "logs", labelKey: "menu.logs" },
  { id: "backups", labelKey: "menu.backups" },
  { id: "cache", labelKey: "menu.cache" },
];

export const WORKSHOP_MENUS: MenuItem[] = [
  { id: "mount", labelKey: "menu.mount" },
  { id: "online", labelKey: "menu.online" },
  { id: "collections", labelKey: "menu.collections" },
  { id: "templates", labelKey: "menu.templates" },
];

export const WORKSPACE_MENUS: MenuItem[] = [
  { id: "prefs", labelKey: "menu.prefs" },
  { id: "theme", labelKey: "menu.theme" },
  { id: "running", labelKey: "menu.running" },
  { id: "plugins", labelKey: "menu.plugins" },
  { id: "presets", labelKey: "menu.presets" },
  { id: "dock", labelKey: "menu.dock" },
  { id: "import", labelKey: "menu.import" },
  { id: "data", labelKey: "menu.data" },
  { id: "trash", labelKey: "menu.trash" },
];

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

/// 控制中心路由状态：当前全域菜单、页面标签与工作区选择。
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
  events: HostEventCenter;
  sidebarCollapsed: Ref<boolean>;
  getDraft(key: string): string | undefined;
  setDraft(key: string, value: string): void;
  refreshWorkspaces(preferredId?: string | null): Promise<void>;
  setNotice(message: string | null): void;
  setSidebarCollapsed(collapsed: boolean): void;
  selectMenu(menu: string): void;
  closeTab(menu: string): void;
  reorderTabs(orderedMenus: string[]): void;
  switchDomain(domain: DomainKey, workspaceId?: string | null, menu?: string): void;
  openGlobalMenu(menu: string): void;
  openWorkspaceDomain(workspaceId: string, menu?: string): void;
  addWorkspace(): void;
}

// 创建控制中心共享状态。
export function createControlStore(client: HostClient): ControlStore {
  const workspaces = ref<WorkspaceView[]>([]);
  const selectedWorkspaceId = ref<string | null>(null);
  const domain = ref<DomainKey>("global");
  const activeMenu = ref<string>("");
  const tabs = ref<ControlTab[]>([]);
  const focusWorkspaceAdd = ref(0);
  const settingsFocus = ref<PluginSettingsFocus | null>(null);
  const sidebarCollapsed = ref(false);
  const drafts = new Map<string, string>();
  const tabGroups = new Map<string, ContextTabs>();
  const events = createHostEventCenter(client);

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

  function setSidebarCollapsed(collapsed: boolean): void {
    sidebarCollapsed.value = collapsed;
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
      const result = await client.api.workspace.list();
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
    events,
    sidebarCollapsed,
    getDraft,
    setDraft,
    refreshWorkspaces,
    setNotice,
    setSidebarCollapsed,
    selectMenu,
    closeTab,
    reorderTabs,
    switchDomain,
    openGlobalMenu,
    openWorkspaceDomain,
    addWorkspace,
  };
}
