// 界面语言状态：读取引导数据里的语言（由宿主按系统 locale 初始化），并随 instance-change 同步更新。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import { isUiLanguage } from "@cogx/shared/language";

/// 引导数据缺失语言时的默认值，不读取浏览器语言。
const DEFAULT_LANGUAGE: UiLanguage = "zh-cn";

/// 只读语言状态：初值来自引导数据，缺失时回退默认语言。
export interface LanguageState {
  get(): UiLanguage;
  applyPush(data: JsonValue): void;
}

// 创建语言状态容器：applyPush 只接受 zh-cn 与 en 两个合法值。
export function createLanguageState(initial: UiLanguage | null): LanguageState {
  let current: UiLanguage = initial ?? DEFAULT_LANGUAGE;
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
