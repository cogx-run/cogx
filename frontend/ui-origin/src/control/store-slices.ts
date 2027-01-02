// 控制中心数据分片：按 ui-api 区域拉取数据写入共享 ref，并提供分片级并发刷新入口。

import type { Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import type { WorkshopGithubSourceView } from "@cogx/shared/types/WorkshopGithubSourceView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createSliceRunner } from "@src/data/slice-runner";
import { emptyDockConfig } from "@src/ui/dock-config";
import { loadPluginModelsBundle } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { SliceKey } from "./store-types";

/// 分片数据写入的响应式容器；由控制中心仓库创建并共享。
export interface StoreSliceState {
  workspaces: Ref<WorkspaceView[]>;
  selectedWorkspaceId: Ref<string | null>;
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
  githubSources: Ref<WorkshopGithubSourceView[]>;
}

/// 分片刷新依赖的仓库回调：错误提示与工作区切换后的上下文同步。
export interface StoreSliceHooks {
  setNotice: (message: string | null) => void;
  onWorkspacesRefreshed: () => void;
  isWorkspaceDomain: () => boolean;
}

/// 分片刷新入口：统一管理并发与初始加载。
export interface StoreSlices {
  runners: Record<SliceKey, () => Promise<void>>;
  initialize(preferredId?: string | null): Promise<void>;
  refreshWorkspaces(preferredId?: string | null): Promise<void>;
  refreshWorkspaceData(): Promise<void>;
  refreshSlices(...keys: SliceKey[]): void;
  setPreferredWorkspace(workspaceId: string): void;
}

// 创建数据分片读取器；workspacePreferredId 用于在刷新期间锁定目标工作区。
export function createStoreSlices(
  client: HostClient,
  state: StoreSliceState,
  hooks: StoreSliceHooks,
): StoreSlices {
  const { api } = client;
  let workspacePreferredId: string | null | undefined;

  async function fetchWorkspaces(): Promise<void> {
    try {
      const result = await api.workspace.list({ page_size: 200 });
      state.workspaces.value = result.items;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
      return;
    }
    const wanted =
      workspacePreferredId === undefined ? state.selectedWorkspaceId.value : workspacePreferredId;
    workspacePreferredId = undefined;
    const exists =
      wanted !== null && state.workspaces.value.some((item) => item.workspace_id === wanted);
    if (exists) {
      state.selectedWorkspaceId.value = wanted;
    } else if (state.workspaces.value.length > 0) {
      state.selectedWorkspaceId.value = state.workspaces.value[0]?.workspace_id ?? null;
    } else {
      state.selectedWorkspaceId.value = null;
    }
    hooks.onWorkspacesRefreshed();
  }

  async function fetchPlugins(): Promise<void> {
    const workspaceId = state.selectedWorkspaceId.value;
    if (workspaceId === null) {
      state.plugins.value = [];
      state.running.value = [];
      return;
    }
    try {
      // 插件模型与运行实例一次拉取同时写入两个分片；控制中心页面不展示授权标记，不再额外拉授权表。
      const bundle = await loadPluginModelsBundle(api, workspaceId, {
        includeRuntime: true,
        includePermissions: false,
      });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.plugins.value = bundle.models;
        state.running.value = bundle.instances;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchPresets(): Promise<void> {
    const workspaceId = state.selectedWorkspaceId.value;
    if (workspaceId === null) {
      state.presets.value = [];
      return;
    }
    try {
      const result = await api.preset.list({ workspace_id: workspaceId, page_size: 200 });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.presets.value = result.items;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchDock(): Promise<void> {
    const workspaceId = state.selectedWorkspaceId.value;
    if (workspaceId === null) {
      state.dock.value = emptyDockConfig();
      return;
    }
    try {
      const result = await api.dock.get({ workspace_id: workspaceId });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.dock.value = result;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchThemes(): Promise<void> {
    const workspaceId = state.selectedWorkspaceId.value;
    if (workspaceId === null) {
      state.themes.value = [];
      state.themeBasePreview.value = null;
      return;
    }
    try {
      const result = await api.theme.list({ workspace_id: workspaceId, page_size: 200 });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.themes.value = result.items;
        state.themeBasePreview.value = result.base_preview;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchGlobalThemes(): Promise<void> {
    try {
      const result = await api.theme.list({ page_size: 200 });
      state.globalThemes.value = result.items;
      state.globalThemeBasePreview.value = result.base_preview;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchSettings(): Promise<void> {
    try {
      const result = await api.settings.get();
      state.settings.value = result;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchUis(): Promise<void> {
    try {
      const result = await api.ui.list({ page_size: 200 });
      state.uis.value = result.items;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchMountSources(): Promise<void> {
    try {
      const result = await api.source.list({ page_size: 200 });
      state.mountSources.value = result.items;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchGithubSources(): Promise<void> {
    try {
      const result = await api.workshop.github_sources({});
      state.githubSources.value = result.items;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  const sliceRunners: Record<SliceKey, () => Promise<void>> = {
    workspaces: createSliceRunner(fetchWorkspaces),
    plugins: createSliceRunner(fetchPlugins),
    // 运行实例与插件模型同源，刷新运行列表即刷新插件分片。
    running: () => sliceRunners.plugins(),
    presets: createSliceRunner(fetchPresets),
    dock: createSliceRunner(fetchDock),
    themes: createSliceRunner(fetchThemes),
    globalThemes: createSliceRunner(fetchGlobalThemes),
    settings: createSliceRunner(fetchSettings),
    uis: createSliceRunner(fetchUis),
    mountSources: createSliceRunner(fetchMountSources),
    githubSources: createSliceRunner(fetchGithubSources),
  };

  function requestSlice(key: SliceKey): Promise<void> {
    return sliceRunners[key]();
  }

  // 推送到达后立即刷新对应分片；并发安全由分片执行器负责，不做时间防抖。
  function refreshSlices(...keys: SliceKey[]): void {
    void flushRefreshes(keys);
  }

  async function flushRefreshes(keys: SliceKey[]): Promise<void> {
    if (keys.includes("workspaces")) {
      await requestSlice("workspaces");
    }
    const tasks: Array<Promise<void>> = [];
    for (const key of keys) {
      if (key !== "workspaces") {
        tasks.push(requestSlice(key));
      }
    }
    await Promise.all(tasks);
  }

  async function refreshWorkspaceData(): Promise<void> {
    if (state.selectedWorkspaceId.value === null) {
      state.plugins.value = [];
      state.running.value = [];
      state.presets.value = [];
      state.dock.value = emptyDockConfig();
      state.themes.value = [];
      state.themeBasePreview.value = null;
      return;
    }
    await Promise.all([
      requestSlice("plugins"),
      requestSlice("presets"),
      requestSlice("dock"),
      requestSlice("themes"),
    ]);
  }

  async function initialize(preferredId?: string | null): Promise<void> {
    workspacePreferredId =
      preferredId === undefined ? state.selectedWorkspaceId.value : preferredId;
    await Promise.all([
      requestSlice("workspaces"),
      requestSlice("settings"),
      requestSlice("uis"),
      requestSlice("globalThemes"),
      requestSlice("mountSources"),
      requestSlice("githubSources"),
    ]);
    if (hooks.isWorkspaceDomain() && state.selectedWorkspaceId.value !== null) {
      await refreshWorkspaceData();
    }
  }

  function refreshWorkspaces(preferredId?: string | null): Promise<void> {
    workspacePreferredId =
      preferredId === undefined ? state.selectedWorkspaceId.value : preferredId;
    return requestSlice("workspaces");
  }

  function setPreferredWorkspace(workspaceId: string): void {
    workspacePreferredId = workspaceId;
  }

  return {
    runners: sliceRunners,
    initialize,
    refreshWorkspaces,
    refreshWorkspaceData,
    refreshSlices,
    setPreferredWorkspace,
  };
}
