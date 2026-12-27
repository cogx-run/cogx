// 工作区窗口共享数据仓库：按 ui-api 区域分片拉取插件模型、预设与程序坞配置，
// 并按推送事件只刷新相关分片；页面只读这里的数据，写操作由具体页面调用宿主 API 完成。

import { ref } from "vue";
import type { Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { createHostEventCenter } from "@src/data/events";
import type { HostEventCenter } from "@src/data/events";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

/// 工作区数据仓库：主窗、独立程序坞与独立预设窗共用同一套拉取与刷新逻辑。
export interface WorkspaceStore {
  /// 本窗口的推送事件中心。
  events: HostEventCenter;
  /// 插件展示模型列表（含运行状态）。
  plugins: Ref<PluginViewModel[]>;
  /// 当前工作区场景预设。
  presets: Ref<PresetView[]>;
  /// 当前工作区程序坞配置。
  dock: Ref<DockConfig>;
  /// 最近一次拉取失败的提示文本。
  notice: Ref<string | null>;
  /// 按需刷新插件、预设与程序坞；多次触发合并为同一轮请求。
  refresh(): Promise<void>;
  /// 只刷新插件模型分片。
  refreshPlugins(): Promise<void>;
  /// 只刷新场景预设分片。
  refreshPresets(): Promise<void>;
  /// 只刷新程序坞配置分片。
  refreshDock(): Promise<void>;
  /// 解除推送订阅与定时器。
  dispose(): void;
}

/// 默认程序坞配置：未从宿主拿到前用于占位。
export function emptyDockConfig(detached = false): DockConfig {
  return { detached, edge: "left", items: [], hidden: [] };
}

type SliceKey = "plugins" | "presets" | "dock";

// 创建指定工作区的数据仓库；workspaceId 在窗口生命周期内固定。
export function createWorkspaceStore(
  client: HostClient,
  workspaceId: string,
  detached = false,
): WorkspaceStore {
  const { api } = client;
  const events = createHostEventCenter(client);
  const plugins = ref<PluginViewModel[]>([]);
  const presets = ref<PresetView[]>([]);
  const dock = ref<DockConfig>(emptyDockConfig(detached));
  const notice = ref<string | null>(null);
  const unsubscribers: Array<() => void> = [];
  const pendingSlices = new Set<SliceKey>();
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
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

  async function fetchDock(): Promise<void> {
    try {
      const result = await api.dock.get({ workspace_id: workspaceId });
      dock.value = result.dock;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  function fetchSlice(key: SliceKey): Promise<void> {
    if (key === "plugins") {
      return fetchPlugins();
    }
    if (key === "presets") {
      return fetchPresets();
    }
    return fetchDock();
  }

  // 每个分片独立合并：请求进行中再次触发只标记补拉一次，调用方等待同一轮结束。
  function makeSliceRunner(key: SliceKey): () => Promise<void> {
    let runningTask: Promise<void> | null = null;
    let rerun = false;
    return () => {
      if (runningTask !== null) {
        rerun = true;
        return runningTask;
      }
      const execute = async (): Promise<void> => {
        do {
          rerun = false;
          await fetchSlice(key);
        } while (rerun);
      };
      runningTask = execute().finally(() => {
        runningTask = null;
      });
      return runningTask;
    };
  }

  const sliceRunners: Record<SliceKey, () => Promise<void>> = {
    plugins: makeSliceRunner("plugins"),
    presets: makeSliceRunner("presets"),
    dock: makeSliceRunner("dock"),
  };

  function requestSlice(key: SliceKey): Promise<void> {
    return sliceRunners[key]();
  }

  async function refresh(): Promise<void> {
    await Promise.all([requestSlice("plugins"), requestSlice("presets"), requestSlice("dock")]);
  }

  // 合并短时间内的多次推送，按分片合并成一次刷新。
  function scheduleRefresh(...keys: SliceKey[]): void {
    if (disposed) {
      return;
    }
    for (const key of keys) {
      pendingSlices.add(key);
    }
    if (refreshTimer !== null) {
      return;
    }
    refreshTimer = globalThis.setTimeout(() => {
      refreshTimer = null;
      const keysNow = Array.from(pendingSlices);
      pendingSlices.clear();
      void Promise.all(keysNow.map(requestSlice));
    }, 50);
  }

  // 推送是否属于当前工作区；没有 workspace_id 字段时按本窗口事件处理。
  function matchesWorkspace(data: JsonValue): boolean {
    if (typeof data !== "object" || data === null || Array.isArray(data)) {
      return true;
    }
    const value = (data as Record<string, unknown>)["workspace_id"];
    return typeof value !== "string" || value === workspaceId;
  }

  unsubscribers.push(
    events.subscribe("plugins-changed", (_event, data) => {
      if (matchesWorkspace(data)) {
        scheduleRefresh("plugins");
      }
    }),
    events.subscribe("presets-changed", (_event, data) => {
      if (matchesWorkspace(data)) {
        scheduleRefresh("presets", "plugins");
      }
    }),
    events.subscribe("dock-changed", (_event, data) => {
      if (matchesWorkspace(data)) {
        scheduleRefresh("dock");
      }
    }),
  );
  client.onOpen(() => {
    void refresh();
  });
  void refresh();

  function dispose(): void {
    if (disposed) {
      return;
    }
    disposed = true;
    if (refreshTimer !== null) {
      globalThis.clearTimeout(refreshTimer);
      refreshTimer = null;
    }
    pendingSlices.clear();
    for (const unsubscribe of unsubscribers) {
      unsubscribe();
    }
    unsubscribers.length = 0;
    events.dispose();
  }

  return {
    events,
    plugins,
    presets,
    dock,
    notice,
    refresh,
    refreshPlugins: () => requestSlice("plugins"),
    refreshPresets: () => requestSlice("presets"),
    refreshDock: () => requestSlice("dock"),
    dispose,
  };
}
