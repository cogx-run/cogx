// 挂载源列表页与详情页共用操作：重新扫描、打开目录，以及先终止运行插件再移除的完整流程。

import { ref } from "vue";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";

/// 挂载源操作状态与动作。
export function useMountSourceActions() {
  const store = useControlStore();
  const { api } = store.client;
  const notice = useToastNotice();
  const rescanningId = ref<string | null>(null);
  const openingId = ref<string | null>(null);
  const removing = ref(false);
  const pendingRemove = ref<MountSourceView | null>(null);
  const pendingRunning = ref<Array<{ workspace_id: string; plugin: RunningPluginView }>>([]);
  const loadingRunning = ref(false);
  const terminatingAll = ref(false);

  async function rescan(sourceId: string): Promise<void> {
    if (rescanningId.value !== null) {
      return;
    }
    rescanningId.value = sourceId;
    try {
      await api.source.mount.rescan({ source_id: sourceId });
      await store.refreshMountSources();
      void store.refreshWorkspaces(store.selectedWorkspaceId.value);
    } catch (error) {
      notice.value = errorMessage(error);
    } finally {
      rescanningId.value = null;
    }
  }

  async function openDir(source: MountSourceView): Promise<void> {
    if (openingId.value !== null) {
      return;
    }
    openingId.value = source.source_id;
    try {
      await api.source.mount.open_dir({ source_id: source.source_id });
    } catch (error) {
      notice.value = errorMessage(error);
    } finally {
      openingId.value = null;
    }
  }

  // 收集全部工作区中属于该挂载源的运行中插件。
  async function loadRunningForSource(source: MountSourceView): Promise<void> {
    loadingRunning.value = true;
    try {
      const prefix = `${source.source_id}.`;
      const found: Array<{ workspace_id: string; plugin: RunningPluginView }> = [];
      for (const workspace of store.workspaces.value) {
        const result = await api.plugin.runtime.list({
          workspace_id: workspace.workspace_id,
          page_size: 200,
        });
        for (const plugin of result.instances) {
          if (plugin.plugin_id.startsWith(prefix)) {
            found.push({ workspace_id: workspace.workspace_id, plugin });
          }
        }
      }
      pendingRunning.value = found;
    } catch (error) {
      notice.value = errorMessage(error);
    } finally {
      loadingRunning.value = false;
    }
  }

  async function askRemove(source: MountSourceView): Promise<void> {
    if (removing.value) {
      return;
    }
    pendingRemove.value = source;
    pendingRunning.value = [];
    await loadRunningForSource(source);
  }

  // 全部终止该源下正在运行的插件，全部结束后才允许确认取消登记。
  async function terminateAllRunning(): Promise<void> {
    const source = pendingRemove.value;
    if (source === null || terminatingAll.value) {
      return;
    }
    terminatingAll.value = true;
    try {
      for (const item of pendingRunning.value) {
        await api.plugin.close({
          workspace_id: item.workspace_id,
          plugin_id: item.plugin.plugin_id,
        });
      }
      await loadRunningForSource(source);
      await store.refreshPlugins();
    } catch (error) {
      notice.value = errorMessage(error);
    } finally {
      terminatingAll.value = false;
    }
  }

  async function confirmRemove(): Promise<boolean> {
    const source = pendingRemove.value;
    if (source === null || removing.value || pendingRunning.value.length > 0) {
      return false;
    }
    removing.value = true;
    try {
      await api.source.mount.remove({ source_id: source.source_id });
      pendingRemove.value = null;
      pendingRunning.value = [];
      await store.refreshMountSources();
      void store.refreshWorkspaces(store.selectedWorkspaceId.value);
      return true;
    } catch (error) {
      notice.value = errorMessage(error);
      return false;
    } finally {
      removing.value = false;
    }
  }

  function closeRemoveDialog(): void {
    if (removing.value) {
      return;
    }
    pendingRemove.value = null;
    pendingRunning.value = [];
  }

  return {
    rescanningId,
    openingId,
    removing,
    pendingRemove,
    pendingRunning,
    loadingRunning,
    terminatingAll,
    rescan,
    openDir,
    askRemove,
    terminateAllRunning,
    confirmRemove,
    closeRemoveDialog,
  };
}
