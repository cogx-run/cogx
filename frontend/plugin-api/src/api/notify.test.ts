// 通知与确认 API 单元测试：参数校验、snake_case wire 字段与确认长等待超时关闭。

import { describe, expect, test } from "bun:test";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createNotifyApi } from "@src/api/notify";
import type { PluginTransport } from "@src/transport/types";

interface RecordedCall {
  method: string;
  params: JsonValue;
  timeout: number | undefined;
}

// 构造记录请求参数的假 WS 传输层。
function createFakeTransport(
  responder: (
    method: string,
    params: JsonValue,
  ) => { result: JsonValue; payload: ArrayBuffer | null },
): { transport: PluginTransport; calls: RecordedCall[] } {
  const calls: RecordedCall[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ method, params, timeout: undefined });
      return responder(method, params).result as T;
    },
    async requestWithPayload<T = JsonValue>(
      method: string,
      params: JsonValue,
      timeout_ms?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      calls.push({ method, params, timeout: timeout_ms });
      const outcome = responder(method, params);
      return { result: outcome.result as T, payload: outcome.payload };
    },
    async requestBinary<T = JsonValue>(
      _method: string,
      _params: JsonValue,
      _payload: ArrayBuffer,
    ): Promise<T> {
      return {} as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(
      _method: string,
      _params: JsonValue,
      _payload: ArrayBuffer,
      _timeout_ms?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      return { result: {} as T, payload: null };
    },
    addOnOpen() {},
    setPushHandler() {},
  };
  return { transport, calls };
}

describe("createNotifyApi", () => {
  // 覆盖：notify 校验 title/body 并透传 data。
  test("notify 参数校验与 wire 字段", async () => {
    const { transport, calls } = createFakeTransport(() => ({
      result: { ok: true },
      payload: null,
    }));
    const api = createNotifyApi(transport);
    expect(await api.notify({ title: "番茄时钟", body: "专注达成", data: { round: 4 } })).toEqual({
      ok: true,
    });
    expect(calls[0]).toEqual({
      method: "notify",
      params: { title: "番茄时钟", body: "专注达成", data: { round: 4 } },
      timeout: undefined,
    });
    expect(await api.notify({ title: "t", body: "b" })).toEqual({ ok: true });
    expect(calls[1]?.params).toEqual({ title: "t", body: "b" });

    await expect(api.notify({ title: 1 as unknown as string, body: "b" })).rejects.toThrow();
    await expect(api.notify({ title: "t", body: null as unknown as string })).rejects.toThrow();
  });

  // 覆盖：confirm 校验字段、转换 snake_case 按钮文案并用 0 超时等待用户应答。
  test("confirm 参数与长等待超时", async () => {
    const { transport, calls } = createFakeTransport(() => ({
      result: { confirmed: true },
      payload: null,
    }));
    const api = createNotifyApi(transport);
    expect(
      await api.confirm({
        title: "删除记录",
        message: "确定删除吗？",
        confirmText: "删除",
        cancelText: "取消",
      }),
    ).toEqual({ confirmed: true });
    expect(calls[0]).toEqual({
      method: "confirm",
      params: {
        title: "删除记录",
        message: "确定删除吗？",
        confirm_text: "删除",
        cancel_text: "取消",
      },
      timeout: 0,
    });

    expect(await api.confirm({ title: "t", message: "m" })).toEqual({ confirmed: true });
    expect(calls[1]?.params).toEqual({ title: "t", message: "m" });

    await expect(api.confirm({ title: "t", message: 1 as unknown as string })).rejects.toThrow();
    await expect(
      api.confirm({ title: "t", message: "m", confirmText: 2 as unknown as string }),
    ).rejects.toThrow();
  });

  // 覆盖：响应形状非法时抛 INVALID_ARGUMENT。
  test("confirm 响应缺少 confirmed 布尔值时报错", async () => {
    const { transport } = createFakeTransport(() => ({
      result: { confirmed: "yes" },
      payload: null,
    }));
    const api = createNotifyApi(transport);
    await expect(api.confirm({ title: "t", message: "m" })).rejects.toThrow();
  });
});
