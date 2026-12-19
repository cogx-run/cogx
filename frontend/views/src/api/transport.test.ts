// 宿主前端 WS 传输层纯逻辑单元测试：覆盖重连退避边界。

import { describe, expect, test } from "bun:test";
import { computeReconnectDelay } from "@shared/protocol/reconnect";

// 重连退避：200ms 起步翻倍、抖动与 5 秒上限。
describe("computeReconnectDelay", () => {
  // 覆盖：指数退避叠加 ±20% 抖动，非法输入回落边界。
  test("指数退避与输入边界", () => {
    expect(computeReconnectDelay(0, 0)).toBe(160);
    expect(computeReconnectDelay(0, 0.5)).toBe(200);
    expect(computeReconnectDelay(0, 1)).toBe(240);
    expect(computeReconnectDelay(1, 0.5)).toBe(400);
    expect(computeReconnectDelay(-3, 0.5)).toBe(200);
    expect(computeReconnectDelay(0, -1)).toBe(160);
    expect(computeReconnectDelay(0, 2)).toBe(240);
    expect(computeReconnectDelay(0, Number.NaN)).toBe(200);
  });

  // 覆盖：最终退避不超过 5 秒上限。
  test("上限 5 秒", () => {
    expect(computeReconnectDelay(5, 0.5)).toBe(5000);
    expect(computeReconnectDelay(100, 1)).toBe(5000);
  });
});
