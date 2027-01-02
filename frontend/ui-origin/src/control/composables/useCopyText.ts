// 文本复制组合式函数：写入剪贴板后按调用方提供的文案键弹出成功或失败轻提示。

import { useI18n } from "vue-i18n";
import { copyToClipboard } from "@src/ui/clipboard";
import { showToast } from "@src/control/toast";

// 创建复制函数；文案键由调用方传入，避免把工坊文案写死在通用工具里。
export function useCopyText(
  successKey: string,
  failureKey: string,
): (text: string) => Promise<void> {
  const { t } = useI18n();
  return async (text: string): Promise<void> => {
    const ok = await copyToClipboard(text);
    showToast(t(ok ? successKey : failureKey), ok ? "success" : "error");
  };
}
