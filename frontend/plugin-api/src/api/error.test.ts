// 错误对象单元测试：对外 ApiError 只保留标准错误码与 message。

import { describe, expect, test } from "bun:test";
import { createApiError } from "@src/api/error";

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
