// 启动目标加载组合式函数：按工作区加载可启动的插件与分屏预设，过滤规则与壁纸模式一致。

import { ref, watch } from "vue";
import type { Ref } from "vue";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

/// 启动目标加载状态与结果。
export interface StartupTargets {
  plugins: Ref<PluginViewModel[]>;
  presets: Ref<PresetView[]>;
  loading: Ref<boolean>;
  loadError: Ref<string | null>;
}

/// 监听工作区标识变化并加载可选启动目标；过期请求按令牌丢弃。
export function useStartupTargets(workspaceId: () => string): StartupTargets {
  const store = useControlStore();
  const { api } = store.client;
  const plugins = ref<PluginViewModel[]>([]);
  const presets = ref<PresetView[]>([]);
  const loading = ref(false);
  const loadError = ref<string | null>(null);
  let loadToken = 0;

  async function loadTargets(targetWorkspaceId: string): Promise<void> {
    loadToken += 1;
    const current = loadToken;
    loading.value = true;
    loadError.value = null;
    plugins.value = [];
    presets.value = [];
    if (targetWorkspaceId.length === 0) {
      loading.value = false;
      return;
    }
    try {
      const [models, presetResult] = await Promise.all([
        loadPluginModels(api, targetWorkspaceId, { includeRuntime: false }),
        api.preset.list({ workspace_id: targetWorkspaceId, page_size: 200 }),
      ]);
      if (current !== loadToken) {
        return;
      }
      plugins.value = models.filter(
        (plugin) => plugin.installed && !plugin.is_weblet && plugin.enabled && plugin.added,
      );
      presets.value = presetResult.items;
    } catch (error) {
      if (current === loadToken) {
        loadError.value = errorMessage(error);
      }
    } finally {
      if (current === loadToken) {
        loading.value = false;
      }
    }
  }

  watch(
    workspaceId,
    (nextWorkspaceId) => {
      void loadTargets(nextWorkspaceId);
    },
    { immediate: true },
  );

  return { plugins, presets, loading, loadError };
}
