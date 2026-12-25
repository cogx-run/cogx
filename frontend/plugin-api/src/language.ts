// 界面语言状态：初值来自引导数据（宿主启动时已按系统 locale 初始化），并随 instance-change 同步更新。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { UiLanguage } from "@src/public-types";
import { isUiLanguage } from "@cogx/shared/language";

/// 只读语言状态：初值来自引导数据，宿主推送后更新。
export interface LanguageState {
  get(): UiLanguage;
  applyPush(data: JsonValue): void;
}

// 创建语言状态容器：applyPush 只接受 zh-cn 与 en 两个合法值。
export function createLanguageState(initial: UiLanguage): LanguageState {
  let current: UiLanguage = initial;
  return {
    get(): UiLanguage {
      return current;
    },
    applyPush(data: JsonValue): void {
      if (typeof data !== "object" || data === null || Array.isArray(data)) {
        return;
      }
      const value = (data as Record<string, unknown>)["language"];
      if (isUiLanguage(value)) {
        current = value;
      }
    },
  };
}
