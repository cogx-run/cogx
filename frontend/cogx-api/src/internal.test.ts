// 内部监听器单元测试：覆盖状态同步上报与保留事件消费。

import { describe, expect, test } from "bun:test";

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { PushFrame } from "@shared/types/PushFrame";
import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";
import { INTERNAL_INJECT_EVENT, INTERNAL_RELOAD_EVENT, createInternalRuntime } from "@src/internal";

interface SentRequest {
  method: string;
  params: JsonValue;
}

function createFakeTransport(): { transport: PluginTransport; sent: SentRequest[] } {
  const sent: SentRequest[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      sent.push({ method, params });
      return Promise.resolve({ ok: true } as unknown as T);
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
  return { transport, sent };
}

function pushFrame(event: string, data: JsonValue): PushFrame {
  return { event, sender: null, data } as unknown as PushFrame;
}

// 插件侧内部监听：只处理 `_cogx_` 前缀事件，非顶层页面不上报状态。
describe("插件侧内部监听器", () => {
  // 覆盖：非顶层页面消费内部事件但不上报页面状态
  test("非顶层页面消费内部事件但不上报状态", () => {
    const { transport, sent } = createFakeTransport();
    const runtime = createInternalRuntime({
      transport,
      isTop: false,
      getVisible: () => true,
      getFocused: () => true,
      getReadyState: () => "complete",
    });
    expect(runtime.handlePush(pushFrame(INTERNAL_RELOAD_EVENT, null))).toBe(true);
    runtime.reportPageState();
    expect(sent).toEqual([]);
  });

  // 覆盖：普通事件不消费，内部保留事件全部消费且不触发状态请求
  test("区分普通事件与内部保留事件", () => {
    const { transport, sent } = createFakeTransport();
    const runtime = createInternalRuntime({
      transport,
      isTop: true,
      getVisible: () => true,
      getFocused: () => true,
      getReadyState: () => "complete",
    });
    expect(runtime.handlePush(pushFrame("_cogx_unknown", { seq: 1 }))).toBe(true);
    expect(runtime.handlePush(pushFrame("ping", { seq: 1 }))).toBe(false);
    expect(sent).toEqual([]);
  });

  // 覆盖：内部 reload 事件调用重载回调
  test("内部 reload 事件调用重载回调", () => {
    const { transport } = createFakeTransport();
    let reloaded = 0;
    const runtime = createInternalRuntime({
      transport,
      isTop: true,
      getVisible: () => true,
      getFocused: () => true,
      getReadyState: () => "complete",
      reloadPage: () => {
        reloaded += 1;
      },
    });
    expect(runtime.handlePush(pushFrame(INTERNAL_RELOAD_EVENT, null))).toBe(true);
    expect(reloaded).toBe(1);
  });

  // 覆盖：注入帧在顶层与 iframe 页面都会交给注入回调，并带走二进制载荷
  test("注入帧在顶层与 iframe 页面都会消费", () => {
    for (const isTop of [true, false]) {
      const { transport } = createFakeTransport();
      const frames: PushFrame[] = [];
      const payloads: Array<ArrayBuffer | null> = [];
      const runtime = createInternalRuntime({
        transport,
        isTop,
        getVisible: () => true,
        getFocused: () => true,
        getReadyState: () => "complete",
        onInject: (frame, payload) => {
          frames.push(frame);
          payloads.push(payload);
        },
      });
      const frame = {
        event: INTERNAL_INJECT_EVENT,
        sender: null,
        data: {},
        binary: true,
      } as unknown as PushFrame;
      const payload = new Uint8Array([7]).buffer;
      expect(runtime.handlePush(frame, payload)).toBe(true);
      expect(frames).toHaveLength(1);
      expect(payloads).toEqual([payload]);
    }
  });

  // 覆盖：ready 参数与状态同步上报携带当前页面状态
  test("ready 参数与状态同步上报携带页面状态", () => {
    const { transport, sent } = createFakeTransport();
    const runtime = createInternalRuntime({
      transport,
      isTop: true,
      getVisible: () => true,
      getFocused: () => true,
      getReadyState: () => "complete",
    });
    expect(runtime.readyParams()).toEqual({
      top: true,
      visible: true,
      focused: true,
      ready_state: "complete",
    });
    runtime.reportPageState();
    expect(sent).toEqual([
      {
        method: "internal.page_state",
        params: { top: true, visible: true, focused: true, ready_state: "complete" },
      },
    ]);
  });

  // 覆盖：状态上报失败不抛出未处理异常
  test("状态上报失败不抛出未处理异常", async () => {
    const transport: PluginTransport = {
      start() {},
      dispose() {},
      request() {
        return Promise.reject(createApiError("DISCONNECTED", "lost", null));
      },
      requestWithPayload() {
        return Promise.reject(createApiError("DISCONNECTED", "lost", null));
      },
      requestBinary() {
        return Promise.reject(createApiError("DISCONNECTED", "lost", null));
      },
      requestWithPayloadBinary() {
        return Promise.reject(createApiError("DISCONNECTED", "lost", null));
      },
      addOnOpen() {},
      setPushHandler() {},
    };
    const runtime = createInternalRuntime({
      transport,
      isTop: true,
      getVisible: () => true,
      getFocused: () => true,
      getReadyState: () => "complete",
    });
    runtime.reportPageState();
    await new Promise<void>((resolve) => {
      setTimeout(resolve, 0);
    });
  });
});
