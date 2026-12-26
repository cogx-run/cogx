// 控制中心页面通用提示与操作包装：统一错误转文案、可选成功提示与刷新，并防止操作重复触发。

import { ref } from "vue";
import type { Ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import { showToast } from "@src/control/toast";
import { useToastNotice } from "@src/control/composables/useToastNotice";

/// 页面提示状态与操作包装。
export interface PageNotice {
  notice: Ref<string | null>;
  busy: Ref<boolean>;
  setNotice(message: string | null): void;
  run(operation: () => Promise<unknown>, message?: string): Promise<void>;
}

// 创建页面提示包装；传入 refresh 时，run 成功后会再执行一次刷新。
export function usePageNotice(refresh?: () => Promise<void> | void): PageNotice {
  const notice = useToastNotice();
  const busy = ref(false);

  function setNotice(message: string | null): void {
    if (message !== null && message.length > 0) {
      showToast(message, "info");
    }
  }

  async function run(operation: () => Promise<unknown>, message?: string): Promise<void> {
    if (busy.value) {
      return;
    }
    busy.value = true;
    notice.value = null;
    try {
      await operation();
      if (message !== undefined) {
        showToast(message, "success");
      }
      if (refresh !== undefined) {
        await refresh();
      }
    } catch (error) {
      showToast(errorMessage(error), "error");
    } finally {
      busy.value = false;
    }
  }

  return { notice, busy, setNotice, run };
}
