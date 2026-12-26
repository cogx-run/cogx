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

/// 控制中心路由状态：当前全域菜单与页面标识。
export interface ControlStore {
  client: HostClient;
  workspaces: Ref<WorkspaceView[]>;
  selectedWorkspaceId: Ref<string | null>;
  domain: Ref<DomainKey>;
  activeMenu: Ref<string>;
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
  const activeMenu = ref<string>("workspaces");
  const focusWorkspaceAdd = ref(0);
  const settingsFocus = ref<PluginSettingsFocus | null>(null);
  const sidebarCollapsed = ref(false);
  const drafts = new Map<string, string>();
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

  function selectMenu(menu: string): void {
    activeMenu.value = menu;
  }

  function switchDomain(next: DomainKey, workspaceId?: string | null, menu?: string): void {
    domain.value = next;
    if (workspaceId !== undefined) {
      selectedWorkspaceId.value = workspaceId;
    }
    if (menu !== undefined) {
      activeMenu.value = menu;
      return;
    }
    if (next === "global") {
      activeMenu.value = "workspaces";
    } else if (next === "workshop") {
      activeMenu.value = "mount";
    } else {
      activeMenu.value = "prefs";
    }
  }

  function openGlobalMenu(menu: string): void {
    domain.value = "global";
    activeMenu.value = menu;
  }

  function openWorkspaceDomain(workspaceId: string, menu = "prefs"): void {
    selectedWorkspaceId.value = workspaceId;
    domain.value = "workspace";
    activeMenu.value = menu;
  }

  function addWorkspace(): void {
    domain.value = "global";
    activeMenu.value = "workspaces";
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
  }

  return {
    client,
    workspaces,
    selectedWorkspaceId,
    domain,
    activeMenu,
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
    switchDomain,
    openGlobalMenu,
    openWorkspaceDomain,
    addWorkspace,
  };
}
