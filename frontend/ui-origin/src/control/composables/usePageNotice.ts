// 控制中心页面通用提示与操作包装：统一错误转文案、可选刷新，并防止操作重复触发。
// 状态与设置都是即时生效的，成功操作不再弹提示，只保留错误与必要引导。

import { ref } from "vue";
import type { Ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import { setNotice as showInfoNotice, showToast } from "@src/control/toast";

/// 页面提示状态与操作包装。
export interface PageNotice {
  busy: Ref<boolean>;
  setNotice(message: string | null): void;
  run(operation: () => Promise<unknown>): Promise<void>;
}

// 创建页面提示包装；传入 refresh 时，run 成功后会在后台再执行一次刷新。
export function usePageNotice(refresh?: () => Promise<void> | void): PageNotice {
  const busy = ref(false);

  function setNotice(message: string | null): void {
    showInfoNotice(message);
  }

  async function run(operation: () => Promise<unknown>): Promise<void> {
    if (busy.value) {
      return;
    }
    busy.value = true;
    try {
      await operation();
      if (refresh !== undefined) {
        await refresh();
      }
    } catch (error) {
      showToast(errorMessage(error), "error");
    } finally {
      busy.value = false;
    }
  }

  return { busy, setNotice, run };
}
