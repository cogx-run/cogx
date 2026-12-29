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
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createSliceRunner } from "@src/data/slice-runner";
import { loadPluginModelsBundle } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { EMPTY_DOCK } from "./store-types";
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
      state.workspaces.value = result.workspaces;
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
      const bundle = await loadPluginModelsBundle(api, workspaceId, {
        includeRuntime: true,
        includePermissions: true,
      });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.plugins.value = bundle.models;
        state.running.value = bundle.instances;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchRunning(): Promise<void> {
    const workspaceId = state.selectedWorkspaceId.value;
    if (workspaceId === null) {
      state.running.value = [];
      return;
    }
    try {
      const result = await api.plugin.instances.list({ workspace_id: workspaceId, page_size: 200 });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.running.value = result.instances;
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
        state.presets.value = result.presets;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchDock(): Promise<void> {
    const workspaceId = state.selectedWorkspaceId.value;
    if (workspaceId === null) {
      state.dock.value = EMPTY_DOCK;
      return;
    }
    try {
      const result = await api.dock.get({ workspace_id: workspaceId });
      if (state.selectedWorkspaceId.value === workspaceId) {
        state.dock.value = result.dock;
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
        state.themes.value = result.themes;
        state.themeBasePreview.value = result.base_preview;
      }
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchGlobalThemes(): Promise<void> {
    try {
      const result = await api.theme.list({ page_size: 200 });
      state.globalThemes.value = result.themes;
      state.globalThemeBasePreview.value = result.base_preview;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchSettings(): Promise<void> {
    try {
      const result = await api.settings.get();
      state.settings.value = result.settings;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchUis(): Promise<void> {
    try {
      const result = await api.ui.list({ page_size: 200 });
      state.uis.value = result.uis;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  async function fetchMountSources(): Promise<void> {
    try {
      const result = await api.source.list({ page_size: 200 });
      state.mountSources.value = result.sources;
    } catch (error) {
      hooks.setNotice(errorMessage(error));
    }
  }

  const sliceRunners: Record<SliceKey, () => Promise<void>> = {
    workspaces: createSliceRunner(fetchWorkspaces),
    plugins: createSliceRunner(fetchPlugins),
    running: createSliceRunner(fetchRunning),
    presets: createSliceRunner(fetchPresets),
    dock: createSliceRunner(fetchDock),
    themes: createSliceRunner(fetchThemes),
    globalThemes: createSliceRunner(fetchGlobalThemes),
    settings: createSliceRunner(fetchSettings),
    uis: createSliceRunner(fetchUis),
    mountSources: createSliceRunner(fetchMountSources),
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
      state.dock.value = EMPTY_DOCK;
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
