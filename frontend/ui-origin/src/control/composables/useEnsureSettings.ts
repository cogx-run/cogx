// 全局设置加载组合式函数：确保设置分片已拉取，统一加载状态与错误提示。

import { ref } from "vue";
import type { Ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";

/// 设置加载状态与入口。
export interface SettingsLoader {
  loading: Ref<boolean>;
  load: () => Promise<void>;
}

/// 创建设置加载器：设置已存在时直接结束，否则刷新 settings 分片并提示失败原因。
export function useEnsureSettings(): SettingsLoader {
  const store = useControlStore();
  const loading = ref(true);

  async function load(): Promise<void> {
    loading.value = true;
    try {
      if (store.settings.value === null) {
        await store.refreshSettings();
      }
    } catch (error) {
      store.setNotice(errorMessage(error));
    } finally {
      loading.value = false;
    }
  }

  return { loading, load };
}
