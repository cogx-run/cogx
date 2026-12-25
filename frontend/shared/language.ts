// 界面语言纯辅助：语言代码校验、归一化与引导数据解析，供宿主与插件前端共用。

import type { UiLanguage } from "./types/UiLanguage";

/// 支持的具体语言代码列表。
export const UI_LANGUAGES: readonly UiLanguage[] = ["zh-cn", "en"];

// 判定任意值是否为受支持的语言代码。
export function isUiLanguage(value: unknown): value is UiLanguage {
  return value === "zh-cn" || value === "en";
}

// 解析可选界面语言字段：只接受 zh-cn 与 en，缺省或非法值统一视为 null。
export function parseUiLanguage(value: unknown): UiLanguage | null {
  if (isUiLanguage(value)) {
    return value;
  }
  return null;
}

// 把系统/浏览器 locale 标签归一化为具体语言：zh 开头为简体中文，其余为英文。
export function normalizeLanguage(tag: string | null | undefined): UiLanguage {
  if (typeof tag === "string" && tag.toLowerCase().startsWith("zh")) {
    return "zh-cn";
  }
  return "en";
}
