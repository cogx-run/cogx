// 错误对象单元测试：对外 ApiError 只保留 code 与 message。

import { describe, expect, test } from "bun:test";
import { apiErrorFromPayload, createApiError } from "@src/api/error";

// 对外 ApiError 构造：只暴露 code 与 message，不再携带跳转地址。
describe("createApiError", () => {
  // 覆盖：保留 code 与 message，且不存在 actionUrl 属性
  test("保留 code 与 message", () => {
    const error = createApiError("NOT_FOUND", "missing");
    expect(error).toBeInstanceOf(Error);
    expect(error.message).toBe("missing");
    expect(error.code).toBe("NOT_FOUND");
    expect("actionUrl" in error).toBe(false);
  });
});

// 线上错误载荷映射：插件与宿主共用 { code, message }。
describe("apiErrorFromPayload", () => {
  // 覆盖：统一错误载荷映射 code 与 message，忽略未知额外字段
  test("映射统一错误载荷", () => {
    const error = apiErrorFromPayload({
      code: "PERMISSION_DENIED",
      message: "denied",
    } as unknown as Parameters<typeof apiErrorFromPayload>[0]);
    expect(error.code).toBe("PERMISSION_DENIED");
    expect(error.message).toBe("denied");
    expect("actionUrl" in error).toBe(false);
  });
});
