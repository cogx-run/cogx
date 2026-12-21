// CogX 前端多语言：共享 JSON 字典 + 当前语言响应式状态。
// 控制中心用 vue-i18n 实例消费同一份字典；原生 TS 窗口用 t() 读取同一份字典。

import { ref } from "vue";
import type { Ref } from "vue";
import type { UiLabels } from "@shared/types/UiLabels";
import type { UiLanguage } from "@shared/types/UiLanguage";
import zhCn from "@src/i18n/locales/zh-cn.json";
import en from "@src/i18n/locales/en.json";
import { setHostErrorTranslator } from "@host-api/error";

/// 支持的语言列表：只含具体语言，没有 system 选项。
export const SUPPORTED_LANGUAGES: readonly UiLanguage[] = ["zh-cn", "en"];

/// 语言名称（语言设置页展示用，不随当前语言变化）。
export const LANGUAGE_NAMES: Record<UiLanguage, string> = {
  "zh-cn": "简体中文",
  en: "English",
};

/// 双语字典：两份 JSON 必须保持完全一致的键集合。
export const i18nMessages: { "zh-cn": typeof zhCn; en: typeof en } = {
  "zh-cn": zhCn,
  en,
};

/// 当前界面语言；控制中心与原生窗口共用同一份响应式状态。
export const currentLanguage: Ref<UiLanguage> = ref("zh-cn");

/// 把浏览器语言标识归一化为具体语言：zh 开头为简体中文，其余为英文。
export function normalizeLanguage(tag: string | null | undefined): UiLanguage {
  if (typeof tag === "string" && tag.toLowerCase().startsWith("zh")) {
    return "zh-cn";
  }
  return "en";
}

/// 读取浏览器语言并归一化；仅在 Rust 未存储语言时用于兜底。
export function detectNavigatorLanguage(): UiLanguage {
  if (typeof navigator === "undefined") {
    return "en";
  }
  return normalizeLanguage(navigator.language);
}

// 按点分路径从指定语言字典中取字符串；缺失返回 null。
function lookup(language: UiLanguage, key: string): string | null {
  let node: unknown = i18nMessages[language] as unknown;
  for (const part of key.split(".")) {
    if (typeof node !== "object" || node === null || Array.isArray(node)) {
      return null;
    }
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === "string" ? node : null;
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

// 把视图层字典接入 host-api 错误翻译器，保持 host-api 不反向依赖界面模块。
setHostErrorTranslator((code) => translate(currentLanguage.value, `errors.${code}`));

/// 判定任意值是否为受支持的语言代码。
export function isUiLanguage(value: unknown): value is UiLanguage {
  return value === "zh-cn" || value === "en";
}

/// 按指定语言构造下发 Rust 的原生界面文案（托盘菜单与窗口标题）。
export function buildUiLabels(language: UiLanguage): UiLabels {
  const pick = (key: string): string => translate(language, key) ?? key;
  return {
    control_window_title: pick("labels.control_window_title"),
    notify_window_title: pick("labels.notify_window_title"),
    confirm_window_title: pick("labels.confirm_window_title"),
    fault_window_title: pick("labels.fault_window_title"),
    auth_window_title: pick("labels.auth_window_title"),
    dock_window_title: pick("labels.dock_window_title"),
    tray_show_control: pick("labels.tray_show_control"),
    tray_workspace_menu: pick("labels.tray_workspace_menu"),
    tray_workspace_empty: pick("labels.tray_workspace_empty"),
    tray_workspace_open: pick("labels.tray_workspace_open"),
    tray_solo_menu: pick("labels.tray_solo_menu"),
    tray_show_all: pick("labels.tray_show_all"),
    tray_hide_all: pick("labels.tray_hide_all"),
    tray_clear_click_through: pick("labels.tray_clear_click_through"),
    tray_solo_empty: pick("labels.tray_solo_empty"),
    tray_solo_hide: pick("labels.tray_solo_hide"),
    tray_solo_show: pick("labels.tray_solo_show"),
    tray_solo_top: pick("labels.tray_solo_top"),
    tray_solo_untop: pick("labels.tray_solo_untop"),
    tray_solo_click_enable: pick("labels.tray_solo_click_enable"),
    tray_solo_click_disable: pick("labels.tray_solo_click_disable"),
    tray_solo_close: pick("labels.tray_solo_close"),
    tray_quit: pick("labels.tray_quit"),
  };
}
