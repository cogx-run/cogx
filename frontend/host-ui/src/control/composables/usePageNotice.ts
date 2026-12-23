// 控制中心页面通用提示与操作包装：统一错误转文案、可选成功提示与刷新。

import { ref } from "vue";
import type { Ref } from "vue";
import { errorMessage } from "@cogx/host-api/error";

/// 页面提示状态与操作包装。
export interface PageNotice {
  notice: Ref<string | null>;
  setNotice(message: string | null): void;
  run(operation: () => Promise<unknown>, message?: string): Promise<void>;
}

// 创建页面提示包装；传入 refresh 时，run 成功后会再执行一次刷新。
export function usePageNotice(refresh?: () => Promise<void> | void): PageNotice {
  const notice = ref<string | null>(null);

  function setNotice(message: string | null): void {
    notice.value = message;
  }

  async function run(operation: () => Promise<unknown>, message?: string): Promise<void> {
    notice.value = null;
    try {
      await operation();
      if (message !== undefined) {
        notice.value = message;
      }
      if (refresh !== undefined) {
        await refresh();
      }
    } catch (error) {
      notice.value = errorMessage(error);
    }
  }

  return { notice, setNotice, run };
}
