// 页面输入草稿：写入 ControlStore 内存，页面销毁后重新挂载仍能恢复输入。

import { ref, watch } from "vue";
import type { Ref } from "vue";
import { useControlStore } from "@src/control/context";

// 创建带草稿恢复的文本输入 ref；key 需在控制中心内唯一。
export function useDraft(key: string, initial: string): Ref<string> {
  const store = useControlStore();
  const value = ref(store.getDraft(key) ?? initial);
  watch(value, (next) => {
    store.setDraft(key, next);
  });
  return value;
}
