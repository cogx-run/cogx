// 控制中心前端状态：基于 ref() 的轻量共享状态，不使用 Pinia。

import { computed, ref } from "vue";
import type { ComputedRef, Ref } from "vue";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";

export type DomainKey = "global" | "workshop" | "workspace";

export interface MenuItem {
  id: string;
  label: string;
}

export const GLOBAL_MENUS: MenuItem[] = [
  { id: "workspaces", label: "工作区管理" },
  { id: "startup", label: "启动偏好" },
  { id: "logs", label: "全局日志" },
  { id: "cache", label: "缓存管理" },
];

export const WORKSHOP_MENUS: MenuItem[] = [
  { id: "mount", label: "挂载源" },
  { id: "online", label: "在线源（实现中）" },
  { id: "collections", label: "CogX 合集（实现中）" },
  { id: "templates", label: "工作区模板（实现中）" },
];

export const WORKSPACE_MENUS: MenuItem[] = [
  { id: "prefs", label: "工作区偏好" },
  { id: "running", label: "运行中的插件" },
  { id: "plugins", label: "插件管理" },
  { id: "presets", label: "分屏预设" },
  { id: "dock", label: "程序坞" },
  { id: "import", label: "插件导入" },
  { id: "data", label: "数据管理" },
  { id: "trash", label: "工作区回收站" },
];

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
  notice: Ref<string | null>;
  focusWorkspaceAdd: Ref<number>;
  settingsFocus: Ref<PluginSettingsFocus | null>;
  selectedWorkspace: ComputedRef<WorkspaceView | null>;
  pushListeners: Set<(event: string, data: JsonValue) => void>;
  refreshWorkspaces(preferredId?: string | null): Promise<void>;
  setNotice(message: string | null): void;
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
  const notice = ref<string | null>(null);
  const focusWorkspaceAdd = ref(0);
  const settingsFocus = ref<PluginSettingsFocus | null>(null);
  const pushListeners = new Set<(event: string, data: JsonValue) => void>();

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
    notice.value = message;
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
      const list = await client.api.listWorkspaces();
      workspaces.value = list;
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
    notice,
    focusWorkspaceAdd,
    settingsFocus,
    selectedWorkspace,
    pushListeners,
    refreshWorkspaces,
    setNotice,
    selectMenu,
    switchDomain,
    openGlobalMenu,
    openWorkspaceDomain,
    addWorkspace,
  };
}
