// 宿主错误映射单元测试：已知错误码按当前语言解释，未知错误码回退后端诊断信息。

import { describe, expect, test } from "bun:test";
import { createHostError, errorDetail, errorMessage, setHostErrorTranslator } from "./error";

describe("errorMessage", () => {
  // 覆盖：注册翻译器后按错误码映射文案，未知错误码回退原始 message
  test("按错误码映射文案", () => {
    setHostErrorTranslator((code) => (code === "NOT_FOUND" ? "找不到目标资源" : null));
    expect(errorMessage(createHostError("NOT_FOUND", "plugin missing"))).toBe("找不到目标资源");
    expect(errorMessage(createHostError("UNKNOWN_CODE", "raw detail"))).toBe("raw detail");
    setHostErrorTranslator(null);
  });

  // 覆盖：非宿主错误直接返回错误文本
  test("普通错误返回原始文本", () => {
    expect(errorMessage(new Error("boom"))).toBe("boom");
    expect(errorMessage("plain")).toBe("plain");
  });
});

describe("errorDetail", () => {
  // 覆盖：优先返回底层诊断文本，空 message 时才回退错误码文案
  test("优先返回诊断文本并回退错误码文案", () => {
    setHostErrorTranslator((code) => (code === "NETWORK_ERROR" ? "网络请求失败" : null));
    expect(
      errorDetail(createHostError("NETWORK_ERROR", "请求 https://example.com 返回 HTTP 404")),
    ).toBe("请求 https://example.com 返回 HTTP 404");
    expect(errorDetail(createHostError("NETWORK_ERROR", "   "))).toBe("网络请求失败");
    setHostErrorTranslator(null);
  });
});
