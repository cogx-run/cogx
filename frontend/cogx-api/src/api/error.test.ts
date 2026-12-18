// 错误对象单元测试：覆盖对外 ApiError 构造与线上错误载荷映射。

import { describe, expect, test } from "bun:test";
import { apiErrorFromPayload, createApiError } from "@src/api/error";

// 对外 ApiError 构造：保留 code、message 与可选 actionUrl。
describe("createApiError", () => {
  // 覆盖：保留 code、message 与 actionUrl
  test("保留 code、message 与 actionUrl", () => {
    const error = createApiError("NOT_FOUND", "missing", "cogx://settings/open?panel=permissions");
    expect(error).toBeInstanceOf(Error);
    expect(error.message).toBe("missing");
    expect(error.code).toBe("NOT_FOUND");
    expect(error.actionUrl).toBe("cogx://settings/open?panel=permissions");
  });

  // 覆盖：没有跳转地址时 actionUrl 为 null
  test("没有跳转地址时 actionUrl 为 null", () => {
    const error = createApiError("INTERNAL", "boom", null);
    expect(error.actionUrl).toBeNull();
    expect(error.code).toBe("INTERNAL");
  });
});

// 线上错误载荷映射：插件错误带 action_url，宿主错误没有该字段。
describe("apiErrorFromPayload", () => {
  // 覆盖：插件错误映射 wire 的 action_url 为 actionUrl
  test("插件错误映射 wire 的 action_url 为 actionUrl", () => {
    const error = apiErrorFromPayload({
      code: "PERMISSION_DENIED",
      message: "denied",
      action_url: "cogx://settings/open",
    });
    expect(error.code).toBe("PERMISSION_DENIED");
    expect(error.message).toBe("denied");
    expect(error.actionUrl).toBe("cogx://settings/open");

    const noAction = apiErrorFromPayload({
      code: "NOT_FOUND",
      message: "missing",
      action_url: null,
    });
    expect(noAction.actionUrl).toBeNull();
  });

  // 覆盖：宿主错误没有 action_url 字段时 actionUrl 为 null
  test("宿主错误没有 action_url 字段时 actionUrl 为 null", () => {
    const error = apiErrorFromPayload({
      code: "NOT_SUPPORTED",
      message: "host method unavailable",
    });
    expect(error.code).toBe("NOT_SUPPORTED");
    expect(error.actionUrl).toBeNull();
  });
});
