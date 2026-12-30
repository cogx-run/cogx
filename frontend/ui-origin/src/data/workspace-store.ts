// 工作区窗口共享数据仓库：按 ui-api 区域分片拉取插件模型、预设与插件坞配置，
// 并按推送事件只刷新相关分片；页面只读这里的数据，写操作由具体页面调用宿主 API 完成。

import { ref } from "vue";
import type { Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createSliceRunner } from "@src/data/slice-runner";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

/// 工作区数据仓库：主窗、独立插件坞与独立预设窗共用同一套拉取与刷新逻辑。
export interface WorkspaceStore {
  /// 插件展示模型列表（含运行状态）。
  plugins: Ref<PluginViewModel[]>;
  /// 当前工作区分屏预设。
  presets: Ref<PresetView[]>;
  /// 全局程序启动器列表（扫描缓存与手动添加）。
  launchers: Ref<LauncherView[]>;
  /// 当前工作区插件坞配置。
  dock: Ref<DockConfig>;
  /// 最近一次拉取失败的提示文本。
  notice: Ref<string | null>;
  /// 首次拉取是否已完成，用于避免窗口打开瞬间闪现空态。
  ready: Ref<boolean>;
  /// 按需刷新插件、预设、程序启动器与插件坞；并发触发由分片执行器合并。
  refresh(): Promise<void>;
  /// 只刷新插件模型分片。
  refreshPlugins(): Promise<void>;
  /// 只刷新分屏预设分片。
  refreshPresets(): Promise<void>;
  /// 只刷新程序启动器分片。
  refreshLaunchers(): Promise<void>;
  /// 只刷新插件坞配置分片。
  refreshDock(): Promise<void>;
  /// 解除推送订阅与定时器。
  dispose(): void;
}

/// 默认插件坞配置：未从宿主拿到前用于占位。
export function emptyDockConfig(detached = false): DockConfig {
  return {
    detached,
    edge: "left",
    items: [],
    hidden: [],
    transparent: true,
    titlebar: false,
    categories: [],
    category_order: ["plugin", "weblet", "preset", "launcher", "hidden"],
    assignments: [],
    collapsed: [],
  };
}

type SliceKey = "plugins" | "presets" | "launchers" | "dock";

// 创建指定工作区的数据仓库；workspaceId 在窗口生命周期内固定。
export function createWorkspaceStore(
  client: HostClient,
  workspaceId: string,
  detached = false,
): WorkspaceStore {
  const { api } = client;
  const plugins = ref<PluginViewModel[]>([]);
  const presets = ref<PresetView[]>([]);
  const launchers = ref<LauncherView[]>([]);
  const dock = ref<DockConfig>(emptyDockConfig(detached));
  const notice = ref<string | null>(null);
  const ready = ref(false);
  let disposed = false;

  async function fetchPlugins(): Promise<void> {
    try {
      plugins.value = await loadPluginModels(api, workspaceId);
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  async function fetchPresets(): Promise<void> {
    try {
      const result = await api.preset.list({ workspace_id: workspaceId });
      presets.value = result.presets;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  async function fetchLaunchers(): Promise<void> {
    try {
      const result = await api.launcher.list();
      if (!result.scanned) {
        // 尚未扫描过系统应用时自动扫描一次，保证插件坞的程序启动器分类可用。
        const scanned = await api.launcher.scan();
        launchers.value = scanned.launchers;
        return;
      }
      launchers.value = result.launchers;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  async function fetchDock(): Promise<void> {
    try {
      const result = await api.dock.get({ workspace_id: workspaceId });
      dock.value = result.dock;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  const sliceRunners: Record<SliceKey, () => Promise<void>> = {
    plugins: createSliceRunner(fetchPlugins),
    presets: createSliceRunner(fetchPresets),
    launchers: createSliceRunner(fetchLaunchers),
    dock: createSliceRunner(fetchDock),
  };

  function requestSlice(key: SliceKey): Promise<void> {
    return sliceRunners[key]();
  }

  async function refresh(): Promise<void> {
    await Promise.all([
      requestSlice("plugins"),
      requestSlice("presets"),
      requestSlice("launchers"),
      requestSlice("dock"),
    ]);
    ready.value = true;
  }

  // 推送到达后立即刷新对应分片；并发安全由分片执行器负责，不做时间防抖。
  function refreshSlices(...keys: SliceKey[]): void {
    if (disposed) {
      return;
    }
    void Promise.all(keys.map(requestSlice));
  }

  // 推送是否属于当前工作区；没有 workspace_id 字段时按本窗口事件处理。
  function matchesWorkspace(id: string | undefined): boolean {
    return id === undefined || id === workspaceId;
  }

  const disposers: Array<() => void> = [
    client.onPush("plugins-changed", (data) => {
      if (matchesWorkspace(data.workspace_id)) {
        refreshSlices("plugins");
      }
    }),
    client.onPush("presets-changed", (data) => {
      if (matchesWorkspace(data.workspace_id)) {
        refreshSlices("presets", "plugins");
      }
    }),
    client.onPush("dock-changed", (data) => {
      if (matchesWorkspace(data.workspace_id)) {
        refreshSlices("dock");
      }
    }),
  ];
  client.onOpen(() => {
    void refresh();
  });
  void refresh();

  function dispose(): void {
    if (disposed) {
      return;
    }
    disposed = true;
    for (const disposeEvent of disposers) {
      disposeEvent();
    }
    disposers.length = 0;
  }

  return {
    plugins,
    presets,
    launchers,
    dock,
    notice,
    ready,
    refresh,
    refreshPlugins: () => requestSlice("plugins"),
    refreshPresets: () => requestSlice("presets"),
    refreshLaunchers: () => requestSlice("launchers"),
    refreshDock: () => requestSlice("dock"),
    dispose,
  };
}
