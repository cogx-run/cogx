// 多语言模块单元测试：字典键对齐、语言归一化与原生文案模板。

import { describe, expect, test } from "bun:test";
import { messages } from "@cogx/i18n";
import { normalizeLanguage } from "@cogx/shared/language";
import { translate } from "@src/i18n";

const en = messages.en;
const zhCn = messages["zh-cn"];

// 把嵌套字典拍平成点分路径键列表。
function flattenKeys(value: unknown, prefix: string): string[] {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return [prefix];
  }
  const keys: string[] = [];
  for (const [key, child] of Object.entries(value as Record<string, unknown>)) {
    keys.push(...flattenKeys(child, prefix.length === 0 ? key : `${prefix}.${key}`));
  }
  return keys;
}

describe("i18n", () => {
  // 覆盖：中英文字典键集合完全一致，且所有叶子都是非空字符串
  test("中英文字典键集合一致", () => {
    const zhKeys = flattenKeys(zhCn, "").sort();
    const enKeys = flattenKeys(en, "").sort();
    expect(zhKeys).toEqual(enKeys);
    for (const key of zhKeys) {
      expect(translate("zh-cn", key)?.length ?? 0).toBeGreaterThan(0);
      expect(translate("en", key)?.length ?? 0).toBeGreaterThan(0);
    }
  });

  // 覆盖：浏览器语言归一化只产出 zh-cn 与 en
  test("语言归一化", () => {
    expect(normalizeLanguage("zh-CN")).toBe("zh-cn");
    expect(normalizeLanguage("zh-TW")).toBe("zh-cn");
    expect(normalizeLanguage("en-US")).toBe("en");
    expect(normalizeLanguage("ja-JP")).toBe("en");
    expect(normalizeLanguage(null)).toBe("en");
  });

  // 覆盖：错误码与托盘模板都已收录，原生文案模板保留占位符
  test("错误码与原生文案模板", () => {
    expect(translate("zh-cn", "errors.NOT_FOUND")?.length ?? 0).toBeGreaterThan(0);
    expect(translate("zh-cn", "labels.control_window_title")?.length ?? 0).toBeGreaterThan(0);
    expect(translate("zh-cn", "labels.tray_more")?.length ?? 0).toBeGreaterThan(0);
    expect(translate("zh-cn", "labels.tray_workspace_open")).toContain("{name}");
    expect(translate("en", "labels.tray_quit")?.length ?? 0).toBeGreaterThan(0);
  });
});
