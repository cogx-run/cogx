// 控制中心前端状态仓库：基于 ref() 的轻量共享状态，不使用 Pinia。
// 读数据按 ui-api 区域分片拉取，每个分片独立合并去重；页面只订阅响应式数据，
// 写操作由各页面调用宿主 API 后按需刷新对应分片。

import { computed, ref, watch } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import type { WorkshopGithubSourceView } from "@cogx/shared/types/WorkshopGithubSourceView";
import type { HostClient, HostPushMap } from "@cogx/ui-api";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { createStoreSlices } from "@src/control/store-slices";
import type { ControlStore, DomainKey, PluginSettingsFocus } from "@src/control/store-types";
import { resolveSourceLabel } from "@src/control/source-label";
import { showToast } from "@src/control/toast";
import { emptyDockConfig } from "@src/ui/dock-config";
import type { PluginViewModel } from "@src/ui/plugin-model";

export type { ControlStore, DomainKey, PluginSettingsFocus } from "@src/control/store-types";

/// 控制中心工作区域支持的菜单标识，用于校验 settings-open 的 panel 参数。
const WORKSPACE_MENUS = new Set([
  "prefs",
  "theme",
  "running",
  "plugins",
  "presets",
  "dock",
  "files",
  "import",
  "data",
  "trash",
]);

// 创建控制中心共享状态。
export function createControlStore(client: HostClient): ControlStore {
  const workspaces = ref<WorkspaceView[]>([]);
  const selectedWorkspaceId = ref<string | null>(null);
  const domain = ref<DomainKey>("global");
  const activeMenu = ref<string>("");
  const focusWorkspaceAdd = ref(0);
  const settingsFocus = ref<PluginSettingsFocus | null>(null);
  // 引导页弹窗开关：无工作区时首次打开控制中心自动打开，也可从工作区管理页重新打开。
  const guideOpen = ref(false);
  // 工作区管理页「选择目录」按钮闪烁提示：引导页跳转过来时置为 true，页面消费后复位。
  const workspaceChoosePulse = ref(false);
  const plugins = ref<PluginViewModel[]>([]);
  const running = ref<RunningPluginView[]>([]);
  const presets = ref<PresetView[]>([]);
  const dock = ref<DockConfig>(emptyDockConfig());
  const themes = ref<ThemeView[]>([]);
  const themeBasePreview = ref<ThemePreviewView | null>(null);
  const globalThemes = ref<ThemeView[]>([]);
  const globalThemeBasePreview = ref<ThemePreviewView | null>(null);
  const settings = ref<GlobalSettings | null>(null);
  const uis = ref<UiView[]>([]);
  const mountSources = ref<MountSourceView[]>([]);
  const githubSources = ref<WorkshopGithubSourceView[]>([]);
  const drafts = new Map<string, string>();
  // 每个域/工作区记住上次查看的菜单，切换回来时直接回到该页面。
  const menuByContext = new Map<string, string>();
  const eventDisposers: Array<() => void> = [];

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

  const slices = createStoreSlices(
    client,
    {
      workspaces,
      selectedWorkspaceId,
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
      githubSources,
    },
    {
      setNotice,
      onWorkspacesRefreshed: () => {
        if (domain.value === "workspace") {
          syncContext();
        }
      },
      isWorkspaceDomain: () => domain.value === "workspace",
    },
  );

  // 推送是否属于当前选中的工作区；没有 workspace_id 字段时按全局事件处理。
  function matchesSelectedWorkspace(id: string | undefined): boolean {
    return id === undefined || id === selectedWorkspaceId.value;
  }

  // 处理 settings-open 定位推送：切到对应工作区页面，有插件标识时高亮目标插件。
  function applySettingsOpen(data: HostPushMap["view.settings_requested"]): void {
    if (data.panel === "workshop-home") {
      switchDomain("workshop", null, "home");
      return;
    }
    const workspaceId = data.workspace_id;
    if (workspaceId.length === 0) {
      return;
    }
    const pluginId = data.plugin_id ?? "";
    const presetId = data.preset_id ?? "";
    const requested = data.panel;
    const hasPlugin = pluginId.length > 0;
    const hasPreset = presetId.length > 0;
    let menu = "prefs";
    if (WORKSPACE_MENUS.has(requested)) {
      menu = requested;
    } else if (hasPlugin) {
      menu = "plugins";
    } else if (hasPreset) {
      menu = "presets";
    }
    // 正在刷新工作区列表时，以本次定位目标为准，避免随后返回的列表把选中项改回默认工作区。
    slices.setPreferredWorkspace(workspaceId);
    openWorkspaceDomain(workspaceId, menu);
    if (hasPlugin || hasPreset) {
      const previousNonce = settingsFocus.value?.nonce ?? 0;
      let focusPanel = requested;
      if (focusPanel.length === 0) {
        focusPanel = hasPlugin ? "permissions" : "presets";
      }
      settingsFocus.value = {
        workspace_id: workspaceId,
        plugin_id: hasPlugin ? pluginId : "",
        preset_id: hasPreset ? presetId : "",
        panel: focusPanel,
        nonce: previousNonce + 1,
      };
    }
  }

  // 统一订阅宿主推送：数据刷新全部收口到仓库，按 ui-api 区域只刷相关分片。
  eventDisposers.push(
    client.onPush("view.settings_requested", (data) => {
      applySettingsOpen(data);
    }),
    client.onPush("workspace.changed", () => {
      slices.refreshSlices("workspaces");
    }),
    client.onPush("plugin.changed", (data) => {
      if (matchesSelectedWorkspace(data.workspace_id)) {
        slices.refreshSlices("plugins");
      }
    }),
    client.onPush("preset.changed", (data) => {
      if (matchesSelectedWorkspace(data.workspace_id)) {
        slices.refreshSlices("presets", "plugins");
      }
    }),
    client.onPush("dock.changed", (data) => {
      if (matchesSelectedWorkspace(data.workspace_id)) {
        slices.refreshSlices("dock");
      }
    }),
    client.onPush("permission.changed", (data) => {
      if (matchesSelectedWorkspace(data.workspace_id)) {
        slices.refreshSlices("plugins");
      }
    }),
    client.onPush("theme.changed", () => {
      slices.refreshSlices("themes", "globalThemes", "settings");
    }),
    client.onPush("language.changed", () => {
      slices.refreshSlices("settings");
    }),
    client.onPush("developer_mode.changed", () => {
      slices.refreshSlices("settings");
    }),
  );

  // 当前域与工作区组合键，用于记住每个上下文上次查看的菜单。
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
      return "home";
    }
    if (selectedWorkspaceId.value === null) {
      return null;
    }
    return "prefs";
  }

  // 把当前上下文同步成单页菜单：无选中工作区时工作区域不显示页面。
  function syncContext(): void {
    if (domain.value === "workspace" && selectedWorkspaceId.value === null) {
      activeMenu.value = "";
      return;
    }
    const remembered = menuByContext.get(contextKey());
    const menu = remembered ?? defaultMenu();
    if (menu === null) {
      activeMenu.value = "";
      return;
    }
    activeMenu.value = menu;
    menuByContext.set(contextKey(), menu);
  }

  function selectMenu(menu: string): void {
    // 工作区域没有选中工作区时页面无法解析，不切换菜单。
    if (domain.value === "workspace" && selectedWorkspaceId.value === null) {
      return;
    }
    activeMenu.value = menu;
    menuByContext.set(contextKey(), menu);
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

  // 解析来源展示名：模板中统一显示源 title，避免把长 source_id 直接展示给用户。
  function sourceLabel(sourceId: string): string {
    return resolveSourceLabel(mountSources.value, githubSources.value, sourceId);
  }

  function openGuide(): void {
    guideOpen.value = true;
  }

  function closeGuide(): void {
    guideOpen.value = false;
  }

  function requestWorkspaceChoosePulse(): void {
    workspaceChoosePulse.value = true;
  }

  function clearWorkspaceChoosePulse(): void {
    workspaceChoosePulse.value = false;
  }

  // 进入工作区域、切换工作区或工作区开关状态变化时统一刷新该工作区的数据切片。
  watch(
    [domain, selectedWorkspaceId, () => selectedWorkspace.value?.open ?? false],
    ([nextDomain, nextWorkspaceId]) => {
      if (nextDomain === "workspace" && nextWorkspaceId !== null) {
        void slices.refreshWorkspaceData();
      }
    },
    { immediate: true },
  );

  function dispose(): void {
    for (const disposeEvent of eventDisposers) {
      disposeEvent();
    }
    eventDisposers.length = 0;
  }

  syncContext();

  return {
    client,
    workspaces,
    selectedWorkspaceId,
    domain,
    activeMenu,
    focusWorkspaceAdd,
    settingsFocus,
    guideOpen,
    workspaceChoosePulse,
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
    githubSources,
    getDraft,
    setDraft,
    initialize: slices.initialize,
    refreshWorkspaces: slices.refreshWorkspaces,
    refreshPlugins: slices.runners.plugins,
    refreshRunning: slices.runners.running,
    refreshPresets: slices.runners.presets,
    refreshDock: slices.runners.dock,
    refreshThemes: slices.runners.themes,
    refreshGlobalThemes: slices.runners.globalThemes,
    refreshSettings: slices.runners.settings,
    refreshUis: slices.runners.uis,
    refreshMountSources: slices.runners.mountSources,
    refreshGithubSources: slices.runners.githubSources,
    sourceLabel,
    setNotice,
    selectMenu,
    switchDomain,
    openWorkspaceDomain,
    addWorkspace,
    openGuide,
    closeGuide,
    requestWorkspaceChoosePulse,
    clearWorkspaceChoosePulse,
    dispose,
  };
}
