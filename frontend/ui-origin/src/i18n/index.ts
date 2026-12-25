// CogX 前端多语言：共享 JSON 字典 + 当前语言响应式状态。
// 控制中心用 vue-i18n 实例消费同一份字典；原生 TS 窗口用 t() 读取同一份字典。

import { ref } from "vue";
import type { Ref } from "vue";
import { messages, lookupMessage } from "@cogx/i18n";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import { isUiLanguage, normalizeLanguage } from "@cogx/shared/language";
import { setHostErrorTranslator } from "@cogx/ui-api/error";

export { isUiLanguage, normalizeLanguage };

/// 支持的语言列表：只含具体语言，没有 system 选项。
export const SUPPORTED_LANGUAGES: readonly UiLanguage[] = ["zh-cn", "en"];

/// 语言名称（语言设置页展示用，不随当前语言变化）。
export const LANGUAGE_NAMES: Record<UiLanguage, string> = {
  "zh-cn": "简体中文",
  en: "English",
};

/// 双语字典：来自 @cogx/i18n，与 Rust 共用同一份 JSON。
export const i18nMessages = messages;

/// 当前界面语言；控制中心与原生窗口共用同一份响应式状态。
export const currentLanguage: Ref<UiLanguage> = ref("zh-cn");

/// 读取浏览器语言并归一化；仅在 Rust 未存储语言时用于兜底。
export function detectNavigatorLanguage(): UiLanguage {
  if (typeof navigator === "undefined") {
    return "en";
  }
  return normalizeLanguage(navigator.language);
}

// 按点分路径从指定语言字典中取字符串；缺失返回 null。
function lookup(language: UiLanguage, key: string): string | null {
  return lookupMessage(language, key);
}

// 把模板里的 {name} 占位符替换为参数值。
function interpolate(template: string, params?: Record<string, string | number>): string {
  if (params === undefined) {
    return template;
  }
  let text = template;
  for (const [name, value] of Object.entries(params)) {
    text = text.replaceAll(`{${name}}`, String(value));
  }
  return text;
}

/// 按当前语言翻译文案：当前语言缺失回退英文，再缺失回退 fallback 或 key。
export function t(
  key: string,
  params?: Record<string, string | number>,
  fallback?: string,
): string {
  const template = lookup(currentLanguage.value, key) ?? lookup("en", key);
  if (template === null) {
    return fallback ?? key;
  }
  return interpolate(template, params);
}

/// 按指定语言翻译文案；两种字典都缺该键时返回 null。
export function translate(
  language: UiLanguage,
  key: string,
  params?: Record<string, string | number>,
): string | null {
  const template = lookup(language, key) ?? lookup("en", key);
  if (template === null) {
    return null;
  }
  return interpolate(template, params);
}

/// 切换当前语言并同步 <html lang>，同时派发窗口级事件供原生 TS 模块重绘文案。
export function applyLanguage(language: UiLanguage): void {
  currentLanguage.value = language;
  if (typeof document !== "undefined") {
    document.documentElement.lang = language;
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("cogx-language-changed", { detail: language }));
  }
}

// 把视图层字典接入 ui-api 错误翻译器，保持 ui-api 不反向依赖界面模块。
setHostErrorTranslator((code) => translate(currentLanguage.value, `errors.${code}`));
