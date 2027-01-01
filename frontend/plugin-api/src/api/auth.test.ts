// 授权申请 API 单元测试：覆盖请求方法与错误透传。

import { describe, expect, test } from "bun:test";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createPluginAuthApi } from "@src/api/auth";
import type { PluginTransport } from "@src/transport/types";

interface RecordedCall {
  method: string;
  params: JsonValue;
}

// 构造记录调用参数的假传输层。
function createFakeTransport(shouldFail = false): {
  transport: PluginTransport;
  calls: RecordedCall[];
} {
  const calls: RecordedCall[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ method, params });
      if (shouldFail) {
        const error = new Error("rate limited") as Error & { code: string };
        error.code = "RATE_LIMITED";
        throw error;
      }
      return { ok: true } as unknown as T;
    },
    async requestWithPayload<T = JsonValue>() {
      return { result: {} as unknown as T, payload: null };
    },
    async requestBinary<T = JsonValue>() {
      return {} as unknown as T;
    },
    async requestWithPayloadBinary<T = JsonValue>() {
      return { result: {} as unknown as T, payload: null };
    },
    addOnOpen() {
      return () => {};
    },
    setPushHandler() {},
  };
  return { transport, calls };
}

describe("createPluginAuthApi", () => {
  // 覆盖：requestAuth 无参调用宿主 requestAuth 方法并返回 ok
  test("requestAuth 调用宿主并返回 ok", async () => {
    const { transport, calls } = createFakeTransport();
    const api = createPluginAuthApi(transport);
    expect(await api.requestAuth()).toEqual({ ok: true });
    expect(calls).toEqual([{ method: "request_auth", params: {} }]);
  });

  // 覆盖：宿主错误原样抛出，由调用方按错误码处理
  test("requestAuth 透传宿主错误", async () => {
    const { transport } = createFakeTransport(true);
    const api = createPluginAuthApi(transport);
    let caught: unknown = null;
    try {
      await api.requestAuth();
    } catch (error) {
      caught = error;
    }
    expect((caught as { code?: string } | null)?.code).toBe("RATE_LIMITED");
  });
});
