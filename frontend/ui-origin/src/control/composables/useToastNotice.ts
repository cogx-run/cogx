// 页面提示兼容层：保留 notice.value 赋值写法，实际写入全局 Toast，不占页面布局。

import { computed } from "vue";
import type { Ref } from "vue";
import { showToast } from "@src/control/toast";

// 返回只写不读的提示 ref：写入非空文本时弹出轻提示。
export function useToastNotice(): Ref<string | null> {
  return computed<string | null>({
    get: () => null,
    set: (value) => {
      if (value !== null && value.length > 0) {
        showToast(value, "info");
      }
    },
  });
}
