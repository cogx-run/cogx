// events API 单元测试：覆盖订阅、解绑与广播的参数与错误边界。

import { describe, expect, test } from "bun:test";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createEventsApi } from "@src/api/events";
import type { EventHandler } from "@src/api/events";
import type { OnOptions } from "@src/api/events";
import { createApiError } from "@src/api/error";
import {
  createFakeTransport,
  expectApiError,
  pushFrame,
  readParamId,
} from "@src/api/events-test-helpers";

// 订阅登记：事件名小写规范化、多事件订阅、失败回滚与宿主 id 对齐。
describe("events.on", () => {
  // 覆盖：单个事件会规范化小写并登记订阅
  test("单个事件会规范化小写并登记订阅", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    const received: unknown[] = [];
    const result = await api.on({
      event: "Ping-Event",
      handler: (context) => {
        received.push(context);
      },
    });
    expect(result).toEqual({ id: 1 });
    expect(requests).toEqual([{ method: "events.on", params: { id: 1, events: ["ping-event"] } }]);
    api.dispatchPush(pushFrame("ping-event", "local.beta", { n: 1 }));
    expect(received).toEqual([{ event: "ping-event", sender: "local.beta", data: { n: 1 } }]);
  });

  // 覆盖：内部保留前缀事件不能订阅，也不会向宿主发请求
  test("拒绝订阅 _cogx_ 内部保留事件", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    await expectApiError(
      api.on({
        event: ["_cogx_reload", "sample"],
        handler: () => {},
      }),
      "INVALID_ARGUMENT",
    );
    await expectApiError(
      api.on({
        event: "_cogx_inject",
        handler: () => {},
      }),
      "INVALID_ARGUMENT",
    );
    expect(requests).toEqual([]);
  });

  // 覆盖：一次订阅多个事件并各自收到推送
  test("一次订阅多个事件并各自收到推送", async () => {
    const { transport } = createFakeTransport();
    const api = createEventsApi(transport);
    const received: string[] = [];
    await api.on({
      event: ["Show", "HIDE"],
      handler: (context) => {
        received.push(context.event);
      },
    });
    api.dispatchPush(pushFrame("show", null, {}));
    api.dispatchPush(pushFrame("hide", null, {}));
    api.dispatchPush(pushFrame("other", null, {}));
    expect(received).toEqual(["show", "hide"]);
  });

  // 覆盖：拒绝非法参数且不发送请求
  test("拒绝非法参数且不发送请求", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    const handler: EventHandler = () => {};
    const invalidOptions: unknown[] = [
      { event: "ping", handler: null },
      { event: undefined, handler },
      { event: 123, handler },
      { event: [], handler },
      { event: [""], handler },
      { event: ["ping", 1], handler },
    ];
    for (const options of invalidOptions) {
      await expectApiError(api.on(options as OnOptions), "INVALID_ARGUMENT");
    }
    expect(requests).toHaveLength(0);
  });

  // 覆盖：宿主拒绝时回滚本地订阅，且回执前推送仍可送达
  test("宿主拒绝时回滚本地订阅", async () => {
    const { transport } = createFakeTransport(async () => {
      throw createApiError("INVALID_ARGUMENT", "bad event");
    });
    const api = createEventsApi(transport);
    let called = 0;
    await expectApiError(
      api.on({
        event: "ping",
        handler: () => {
          called += 1;
        },
      }),
      "INVALID_ARGUMENT",
    );
    api.dispatchPush(pushFrame("ping", "local.beta", null));
    expect(called).toBe(0);
  });

  // 覆盖：宿主回执到达前的推送也能送达
  test("宿主回执到达前的推送也能送达", async () => {
    let resolveRequest: (value: JsonValue) => void = () => {};
    const pending = new Promise<JsonValue>((resolve) => {
      resolveRequest = resolve;
    });
    const { transport } = createFakeTransport(async () => pending);
    const api = createEventsApi(transport);
    const received: string[] = [];
    const onPromise = api.on({
      event: "ping",
      handler: (context) => {
        received.push(context.event);
      },
    });
    api.dispatchPush(pushFrame("ping", "local.beta", null));
    expect(received).toEqual(["ping"]);
    resolveRequest({ id: 1 });
    expect(await onPromise).toEqual({ id: 1 });
  });

  // 覆盖：宿主返回不同订阅 id 时以宿主为准并支持解绑
  test("宿主返回不同订阅 id 时以宿主为准并支持解绑", async () => {
    const { transport, requests } = createFakeTransport(async () => ({ id: 7 }));
    const api = createEventsApi(transport);
    let called = 0;
    const result = await api.on({
      event: "ping",
      handler: () => {
        called += 1;
      },
    });
    expect(result).toEqual({ id: 7 });
    api.dispatchPush(pushFrame("ping", "local.beta", null));
    expect(called).toBe(1);
    expect(await api.off({ id: 7 })).toEqual({ ok: true });
    expect(requests[1]).toEqual({ method: "events.off", params: { id: 7 } });
    api.dispatchPush(pushFrame("ping", "local.beta", null));
    expect(called).toBe(1);
  });
});

// 解绑订阅：不存在的 id 幂等、非法 id 拒绝、宿主拒绝时保留本地记录。
describe("events.off", () => {
  // 覆盖：解绑不存在的 id 幂等返回 ok 且不发请求
  test("解绑不存在的 id 幂等返回 ok 且不发请求", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    expect(await api.off({ id: 99 })).toEqual({ ok: true });
    expect(requests).toHaveLength(0);
  });

  // 覆盖：非法 id 抛出 INVALID_ARGUMENT
  test("非法 id 抛出 INVALID_ARGUMENT", async () => {
    const { transport } = createFakeTransport();
    const api = createEventsApi(transport);
    await expectApiError(api.off({ id: "1" as unknown as number }), "INVALID_ARGUMENT");
    await expectApiError(api.off({ id: Number.NaN }), "INVALID_ARGUMENT");
    await expectApiError(api.off({ id: 1.5 }), "INVALID_ARGUMENT");
    await expectApiError(api.off({ id: -1 }), "INVALID_ARGUMENT");
  });

  // 覆盖：宿主拒绝解绑时保留本地订阅
  test("宿主拒绝解绑时保留本地订阅", async () => {
    let failOff = false;
    const { transport } = createFakeTransport(async (method, params) => {
      if (method === "events.on") {
        const id = readParamId(params);
        return { id: id ?? 0 } as JsonValue;
      }
      if (failOff) {
        throw createApiError("DISCONNECTED", "lost");
      }
      return { ok: true };
    });
    const api = createEventsApi(transport);
    let called = 0;
    await api.on({
      event: "ping",
      handler: () => {
        called += 1;
      },
    });
    failOff = true;
    await expectApiError(api.off({ id: 1 }), "DISCONNECTED");
    api.dispatchPush(pushFrame("ping", null, null));
    expect(called).toBe(1);
  });

  // 覆盖：解绑已存在订阅后删除本地记录并通知宿主
  test("解绑已存在订阅后删除本地记录并通知宿主", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    let called = 0;
    await api.on({
      event: "ping",
      handler: () => {
        called += 1;
      },
    });
    expect(await api.off({ id: 1 })).toEqual({ ok: true });
    expect(requests[1]).toEqual({ method: "events.off", params: { id: 1 } });
    api.dispatchPush(pushFrame("ping", null, null));
    expect(called).toBe(0);
    // 再解绑同 id 仍幂等
    expect(await api.off({ id: 1 })).toEqual({ ok: true });
    expect(requests).toHaveLength(2);
  });
});

// 广播事件：最小/完整参数、非法事件名与 undefined 字段拒绝、宿主错误透传。
describe("events.emit", () => {
  // 覆盖：内部保留前缀事件不能发送，大小写不敏感且不发请求
  test("拒绝发送 _cogx_ 内部保留事件", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    await expectApiError(api.emit({ event: "_cogx_inject", data: {} }), "INVALID_ARGUMENT");
    await expectApiError(api.emit({ event: "_COGX_PING" }), "INVALID_ARGUMENT");
    expect(requests).toEqual([]);
  });

  // 覆盖：最小参数与完整参数
  test("最小参数与完整参数", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    expect(await api.emit({ event: "ping" })).toEqual({ ok: true });
    expect(await api.emit({ event: "ping", data: null })).toEqual({ ok: true });
    expect(await api.emit({ event: "ping", data: { n: 1 }, targets: ["pet*", "local.a"] })).toEqual(
      { ok: true },
    );
    expect(requests).toEqual([
      { method: "events.emit", params: { event: "ping" } },
      { method: "events.emit", params: { event: "ping", data: null } },
      {
        method: "events.emit",
        params: { event: "ping", data: { n: 1 }, targets: ["pet*", "local.a"] },
      },
    ]);
  });

  // 覆盖：非法事件名与 undefined 字段被拒
  test("非法事件名与 undefined 字段被拒", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    await expectApiError(api.emit({ event: "" }), "INVALID_ARGUMENT");
    await expectApiError(api.emit({ event: 1 as unknown as string }), "INVALID_ARGUMENT");
    await expectApiError(
      api.emit({ event: "ping", data: undefined } as unknown as { event: string }),
      "INVALID_ARGUMENT",
    );
    await expectApiError(
      api.emit({ event: "ping", targets: undefined } as unknown as { event: string }),
      "INVALID_ARGUMENT",
    );
    expect(requests).toHaveLength(0);
  });

  // 覆盖：宿主拒绝时透传错误
  test("宿主拒绝时透传错误", async () => {
    const { transport } = createFakeTransport(async () => {
      throw createApiError("NOT_FOUND", "target missing");
    });
    const api = createEventsApi(transport);
    await expectApiError(api.emit({ event: "ping", targets: ["ghost"] }), "NOT_FOUND");
  });

  // 覆盖：ArrayBuffer 数据走二进制请求并标记 data_type=binary
  test("二进制数据走 requestBinary 并标记 data_type", async () => {
    const { transport, requests } = createFakeTransport();
    const binaryCalls: Array<{
      method: string;
      params: JsonValue;
      payload: ArrayBuffer;
    }> = [];
    transport.requestBinary = async <T = JsonValue>(
      method: string,
      params: JsonValue,
      payload: ArrayBuffer,
    ): Promise<T> => {
      binaryCalls.push({ method, params, payload });
      return { ok: true } as unknown as T;
    };
    const api = createEventsApi(transport);
    const payload = new Uint8Array([1, 2, 3]).buffer;
    expect(await api.emit({ event: "ping", data: payload })).toEqual({ ok: true });
    expect(requests).toEqual([]);
    expect(binaryCalls).toHaveLength(1);
    expect(binaryCalls[0]?.method).toBe("events.emit");
    expect(binaryCalls[0]?.params).toEqual({ event: "ping", data_type: "binary" });
    expect(new Uint8Array(binaryCalls[0]!.payload)).toEqual(new Uint8Array([1, 2, 3]));
  });
});
