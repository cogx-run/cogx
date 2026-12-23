// 定时器 API 单元测试：覆盖参数校验、方法名/字段、重连重放与推送回调分发。

import { describe, expect, test } from "bun:test";

import type { CogxApiError } from "@src/api/error";
import { createApiError } from "@src/api/error";
import { TIMER_PUSH_EVENT, createTimerApi, publicTimerApi } from "@src/api/timer";
import type { TimerHandlerContext } from "@src/api/timer";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { PluginTransport } from "@src/transport/types";

interface RecordedCall {
  method: string;
  params: JsonValue;
}

// 组装只记录请求的假传输层。
function createFakeTransport(options?: { failMethod?: string }): {
  transport: PluginTransport;
  calls: RecordedCall[];
} {
  const calls: RecordedCall[] = [];
  const respond = (method: string, params: JsonValue): JsonValue => {
    if (options?.failMethod === method) {
      throw createApiError("TOO_MANY", "timer limit", null);
    }
    if (method === "timer.every" || method === "timer.after" || method === "timer.at") {
      const record = params as Record<string, JsonValue>;
      return { id: record["id"] as number };
    }
    return { ok: true };
  };
  const transport: Partial<PluginTransport> = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ method, params });
      return respond(method, params) as T;
    },
    async requestWithPayload<T = JsonValue>(): Promise<{
      result: T;
      payload: ArrayBuffer | null;
    }> {
      return { result: {} as T, payload: null };
    },
    async requestBinary<T = JsonValue>(): Promise<T> {
      return {} as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(): Promise<{
      result: T;
      payload: ArrayBuffer | null;
    }> {
      return { result: {} as T, payload: null };
    },
    addOnOpen() {},
    setPushHandler() {},
  };
  return { transport: transport as PluginTransport, calls };
}

// 构造定时回调推送帧。
function pushFrame(data: JsonValue): PushFrame {
  return { event: TIMER_PUSH_EVENT, sender: "CogX", data, binary: false } as PushFrame;
}

// 覆盖：every/after/at 发送正确方法名与参数，id 从 1 递增，clear 请求 timer.clear。
describe("createTimerApi 注册与取消", () => {
  // 覆盖：every/after/at 与 timer.clear 的 wire 参数格式。
  test("三种定时器与 clear 的参数格式", async () => {
    const { transport, calls } = createFakeTransport();
    const api = createTimerApi(transport);
    const noop = () => {};
    expect(await api.every({ ms: 1000, handler: noop })).toEqual({ id: 1 });
    expect(await api.after({ ms: 500, handler: noop })).toEqual({ id: 2 });
    expect(await api.at({ time: 1765584000123, handler: noop })).toEqual({ id: 3 });
    expect(await api.clear({ id: 2 })).toEqual({ ok: true });

    expect(calls[0]).toEqual({ method: "timer.every", params: { id: 1, ms: 1000 } });
    expect(calls[1]).toEqual({ method: "timer.after", params: { id: 2, ms: 500 } });
    expect(calls[2]).toEqual({
      method: "timer.at",
      params: { id: 3, time: 1765584000123 },
    });
    expect(calls[3]).toEqual({ method: "timer.clear", params: { id: 2 } });
  });

  // 覆盖：非法定时参数在发请求前被拒绝，不登记本地记录。
  test("非法参数在发请求前抛出 INVALID_ARGUMENT", async () => {
    const { transport, calls } = createFakeTransport();
    const api = createTimerApi(transport);
    const handler = () => {};
    const badCases: Array<() => Promise<unknown>> = [
      () => api.every({ ms: 0, handler }),
      () => api.every({ ms: -5, handler }),
      () => api.every({ ms: 1.5, handler }),
      () => api.after({ ms: Number.NaN, handler }),
      () => api.at({ time: 0, handler }),
      () => api.every({ ms: 100, handler: "not-a-function" as never }),
      () => api.clear({ id: -1 }),
      () => api.clear({ id: 1.2 }),
    ];
    for (const invoke of badCases) {
      let code = "";
      try {
        await invoke();
      } catch (error) {
        code = (error as CogxApiError).code;
      }
      expect(code).toBe("INVALID_ARGUMENT");
    }
    expect(calls.length).toBe(0);
  });

  // 覆盖：宿主注册失败时回滚本地记录，重连重放不会带上它。
  test("宿主注册失败时回滚本地记录且不参与重放", async () => {
    const { transport, calls } = createFakeTransport({ failMethod: "timer.every" });
    const api = createTimerApi(transport);
    let code = "";
    try {
      await api.every({ ms: 100, handler: () => {} });
    } catch (error) {
      code = (error as CogxApiError).code;
    }
    expect(code).toBe("TOO_MANY");
    calls.length = 0;
    api.replayTimers();
    expect(calls.length).toBe(0);
  });
});

// 覆盖：重连后只重放仍存活的定时器。
describe("replayTimers", () => {
  // 覆盖：取消后的定时器从重放列表移除。
  test("已取消的定时器不再重放", async () => {
    const { transport, calls } = createFakeTransport();
    const api = createTimerApi(transport);
    await api.every({ ms: 1000, handler: () => {} });
    await api.after({ ms: 500, handler: () => {} });
    await api.clear({ id: 2 });
    calls.length = 0;
    api.replayTimers();
    expect(calls).toEqual([{ method: "timer.every", params: { id: 1, ms: 1000 } }]);
  });
});

// 覆盖：推送回调按 id 匹配，every 保留登记，after/at 触发后移除；非法载荷被静默消费。
describe("dispatchPush", () => {
  // 覆盖：到期的周期/单次定时器分发参数与移除语义。
  test("分发回调参数并区分周期与单次", async () => {
    const { transport } = createFakeTransport();
    const api = createTimerApi(transport);
    const received: TimerHandlerContext[] = [];
    await api.every({
      ms: 1000,
      handler: (context) => {
        received.push(context);
      },
    });
    await api.after({
      ms: 500,
      handler: (context) => {
        received.push(context);
      },
    });

    expect(api.dispatchPush(pushFrame({ id: 1, now: 1000, elapsed: 1000, missed: 0 }))).toBe(true);
    expect(api.dispatchPush(pushFrame({ id: 2, now: 1500, elapsed: 500, missed: 0 }))).toBe(true);
    // after 已移除，重复推送不会再次触发
    api.dispatchPush(pushFrame({ id: 2, now: 1501, elapsed: 500, missed: 0 }));
    expect(received).toEqual([
      { now: 1000, elapsed: 1000, missed: 0 },
      { now: 1500, elapsed: 500, missed: 0 },
    ]);

    // every 仍保留登记
    api.dispatchPush(pushFrame({ id: 1, now: 2000, elapsed: 1000, missed: 3 }));
    expect(received.length).toBe(3);
    expect(received[2]).toEqual({ now: 2000, elapsed: 1000, missed: 3 });
  });

  // 覆盖：非定时推送交回后续处理器，非法定时载荷被消费且不抛异常。
  test("非定时推送返回 false，非法载荷消费但不抛异常", async () => {
    const { transport } = createFakeTransport();
    const api = createTimerApi(transport);
    expect(
      api.dispatchPush({ event: "other", sender: "CogX", data: {}, binary: false } as PushFrame),
    ).toBe(false);
    for (const bad of [
      null,
      { id: "1", now: 1, elapsed: 1, missed: 0 },
      { id: 1, now: 1, elapsed: -1, missed: 0 },
      { id: 1, now: 1, elapsed: 1, missed: -1 },
    ]) {
      expect(api.dispatchPush(pushFrame(bad as JsonValue))).toBe(true);
    }
  });

  // 覆盖：对外公开的 timer 对象只暴露 every/after/at/clear 四个方法。
  test("公开接口只暴露四个方法", () => {
    const { transport } = createFakeTransport();
    const publicApi = publicTimerApi(createTimerApi(transport));
    expect(Object.keys(publicApi).sort()).toEqual(["after", "at", "clear", "every"]);
  });
});
