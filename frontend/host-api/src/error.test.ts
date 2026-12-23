// 宿主错误映射单元测试：已知错误码按当前语言解释，未知错误码回退后端诊断信息。

import { describe, expect, test } from "bun:test";
import { createHostError, errorMessage, setHostErrorTranslator } from "@cogx/host-api/error";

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
