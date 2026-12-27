// 工作区窗口共享数据仓库：统一从宿主拉取插件模型、预设与程序坞配置，并按推送事件刷新。
// 页面只读这里的数据，写操作（打开插件、保存顺序等）由具体页面调用宿主 API 完成。

import { ref } from "vue";
import type { Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { PresetView } from "@cogx/shared/types/PresetView";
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
  /// 全量刷新插件、预设与程序坞。
  refresh(): Promise<void>;
  /// 只刷新插件模型。
  refreshPlugins(): Promise<void>;
  /// 只刷新场景预设。
  refreshPresets(): Promise<void>;
  /// 只刷新程序坞配置。
  refreshDock(): Promise<void>;
  /// 解除推送订阅与定时器。
  dispose(): void;
}

/// 默认程序坞配置：未从宿主拿到前用于占位。
export function emptyDockConfig(detached = false): DockConfig {
  return { detached, edge: "left", items: [], hidden: [] };
}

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
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
  let disposed = false;

  async function refreshPlugins(): Promise<void> {
    try {
      plugins.value = await loadPluginModels(api, workspaceId);
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  async function refreshPresets(): Promise<void> {
    try {
      const result = await api.preset.list({ workspace_id: workspaceId });
      presets.value = result.presets;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  async function refreshDock(): Promise<void> {
    try {
      const result = await api.dock.get({ workspace_id: workspaceId });
      dock.value = result.dock;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  async function refresh(): Promise<void> {
    try {
      const [nextPlugins, nextPresets, nextDock] = await Promise.all([
        loadPluginModels(api, workspaceId),
        api.preset.list({ workspace_id: workspaceId }),
        api.dock.get({ workspace_id: workspaceId }),
      ]);
      if (disposed) {
        return;
      }
      plugins.value = nextPlugins;
      presets.value = nextPresets.presets;
      dock.value = nextDock.dock;
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  // 合并短时间内的多次推送，避免一次打开插件触发多轮重复拉取。
  function scheduleRefresh(): void {
    if (disposed) {
      return;
    }
    if (refreshTimer !== null) {
      globalThis.clearTimeout(refreshTimer);
    }
    refreshTimer = globalThis.setTimeout(() => {
      refreshTimer = null;
      void refresh();
    }, 50);
  }

  unsubscribers.push(
    events.subscribe("plugins-changed", scheduleRefresh),
    events.subscribe("presets-changed", scheduleRefresh),
    events.subscribe("dock-changed", scheduleRefresh),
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
    refreshPlugins,
    refreshPresets,
    refreshDock,
    dispose,
  };
}
