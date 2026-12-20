// 界面语言状态：读取引导数据里的语言，并随宿主推送 language-changed 同步更新。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { UiLanguage } from "@shared/types/UiLanguage";

/// 把浏览器语言标识归一化为 CogX 支持的具体语言：zh 开头为简体中文，其余为英文。
export function normalizeLanguage(tag: string | null | undefined): UiLanguage {
  if (typeof tag === "string" && tag.toLowerCase().startsWith("zh")) {
    return "zh-cn";
  }
  return "en";
}

// 读取当前页面的浏览器语言；非浏览器测试环境回退英文。
function detectLanguage(): UiLanguage {
  if (typeof navigator === "undefined") {
    return "en";
  }
  return normalizeLanguage(navigator.language);
}

/// 只读语言状态：初值来自引导数据，空值按浏览器语言兜底。
export interface LanguageState {
  get(): UiLanguage;
  applyPush(data: JsonValue): void;
}

// 创建语言状态容器：applyPush 只接受 zh-cn 与 en 两个合法值。
export function createLanguageState(initial: UiLanguage | null): LanguageState {
  let current: UiLanguage = initial ?? detectLanguage();
  return {
    get(): UiLanguage {
      return current;
    },
    applyPush(data: JsonValue): void {
      if (typeof data !== "object" || data === null || Array.isArray(data)) {
        return;
      }
      const value = (data as Record<string, unknown>)["language"];
      if (value === "zh-cn" || value === "en") {
        current = value;
      }
    },
  };
}
