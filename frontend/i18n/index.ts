// CogX 共享字典：Rust 与前端都从同一份 JSON 取用户可读文案。
// 这里只提供最小查询能力，界面层的响应式语言状态仍由 @cogx/ui-origin 维护。

import zhCn from "./locales/zh-cn.json";
import en from "./locales/en.json";

/// 支持的语言代码，与 Rust 的 UiLanguage 序列化结果一致。
export type MessageLanguage = "zh-cn" | "en";

/// 双语字典：两份 JSON 必须保持完全一致的键集合。
export const messages: { "zh-cn": typeof zhCn; en: typeof en } = {
  "zh-cn": zhCn,
  en,
};

// 按点分路径从指定语言字典中取字符串；缺失返回 null。
export function lookupMessage(language: MessageLanguage, key: string): string | null {
  let node: unknown = messages[language] as unknown;
  for (const part of key.split(".")) {
    if (typeof node !== "object" || node === null || Array.isArray(node)) {
      return null;
    }
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === "string" ? node : null;
}
