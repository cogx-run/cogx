// 外部打开 API 单元测试：覆盖参数校验与 wire 字段。

import { describe, expect, test } from "bun:test";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createOpenUrlApi } from "@src/api/open-url";
import type { PluginTransport } from "@src/transport/types";

interface RecordedCall {
  method: string;
  params: JsonValue;
}

// 构造记录请求参数的假传输层。
function createFakeTransport(): { transport: PluginTransport; calls: RecordedCall[] } {
  const calls: RecordedCall[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ method, params });
      return { ok: true } as unknown as T;
    },
    async requestWithPayload<T = JsonValue>() {
      return { result: { ok: true } as unknown as T, payload: null };
    },
    async requestBinary<T = JsonValue>() {
      return { ok: true } as unknown as T;
    },
    async requestWithPayloadBinary<T = JsonValue>() {
      return { result: { ok: true } as unknown as T, payload: null };
    },
    addOnOpen() {},
    setPushHandler() {},
  };
  return { transport, calls };
}

describe("createOpenUrlApi", () => {
  // 覆盖：合法地址以 openUrl 方法发出，返回 { ok: true }。
  test("openUrl 参数与返回值", async () => {
    const { transport, calls } = createFakeTransport();
    const api = createOpenUrlApi(transport);
    expect(await api.openUrl({ url: "https://cogx.run" })).toEqual({ ok: true });
    expect(calls[0]).toEqual({
      method: "openUrl",
      params: { url: "https://cogx.run" },
    });
  });

  // 覆盖：缺失、空白或非字符串地址抛出 INVALID_ARGUMENT，且不发请求。
  test("openUrl 拒绝非法参数", async () => {
    const { transport, calls } = createFakeTransport();
    const api = createOpenUrlApi(transport);
    await expect(api.openUrl({ url: "" })).rejects.toThrow();
    await expect(api.openUrl({ url: "   " })).rejects.toThrow();
    await expect(api.openUrl({ url: 1 as unknown as string })).rejects.toThrow();
    expect(calls).toHaveLength(0);
  });
});
