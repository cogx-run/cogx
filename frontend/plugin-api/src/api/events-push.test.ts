// events API 推送侧单元测试：覆盖重连重放、推送分发与宿主保留事件类型收窄。

import { describe, expect, test } from "bun:test";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createEventsApi } from "@src/api/events";
import { createApiError } from "@src/api/error";
import { createFakeTransport, pushFrame, readParamId } from "@src/api/events-test-helpers";

// 重连重放：保持订阅 id 稳定，重放失败只记录错误不抛出未捕获异常。
describe("events.replaySubscriptions", () => {
  // 覆盖：按本地注册表重放全部订阅并保持 id 稳定
  test("按本地注册表重放全部订阅并保持 id 稳定", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    await api.on({ event: "ping", handler: () => {} });
    await api.on({ event: ["show", "hide"], handler: () => {} });
    requests.length = 0;
    api.replaySubscriptions();
    expect(requests).toEqual([
      { method: "events.on", params: { id: 1, events: ["ping"] } },
      { method: "events.on", params: { id: 2, events: ["show", "hide"] } },
    ]);
    await Promise.resolve();
  });

  // 覆盖：重放失败不会抛出未捕获异常
  test("重放失败不会抛出未捕获异常", async () => {
    let onCalls = 0;
    const { transport } = createFakeTransport(async (method, params): Promise<JsonValue> => {
      if (method === "events.on") {
        onCalls += 1;
        if (onCalls === 1) {
          const id = readParamId(params);
          if (id !== null) {
            return { id };
          }
        }
        throw createApiError("DISCONNECTED", "lost");
      }
      return { ok: true };
    });
    const api = createEventsApi(transport);
    await api.on({ event: "ping", handler: () => {} });
    const original = console.error;
    const logged: unknown[] = [];
    console.error = (...args: unknown[]) => {
      logged.push(args);
    };
    try {
      api.replaySubscriptions();
      await Promise.resolve();
      await Promise.resolve();
      expect(logged).toHaveLength(1);
    } finally {
      console.error = original;
    }
  });
});

// 推送分发：命中多个订阅时全部调用，同步抛错与异步拒绝不影响其他处理器。
describe("events.dispatchPush", () => {
  // 覆盖：多个匹配订阅都调用，异常处理器不影响其他处理器
  test("多个匹配订阅都调用，异常处理器不影响其他处理器", async () => {
    const { transport } = createFakeTransport();
    const api = createEventsApi(transport);
    const calls: string[] = [];
    const original = console.error;
    console.error = () => {};
    try {
      await api.on({
        event: "ping",
        handler: () => {
          calls.push("throw");
          throw new Error("boom");
        },
      });
      await api.on({
        event: "ping",
        handler: async () => {
          calls.push("reject");
          throw new Error("async boom");
        },
      });
      await api.on({
        event: "ping",
        handler: () => {
          calls.push("ok");
        },
      });
      api.dispatchPush(pushFrame("ping", "local.beta", { n: 2 }));
      await Promise.resolve();
      await Promise.resolve();
      expect(calls).toEqual(["throw", "reject", "ok"]);
    } finally {
      console.error = original;
    }
  });

  // 覆盖：二进制推送把原始载荷交给处理器，不读取 frame.data
  test("二进制推送处理器收到 ArrayBuffer 载荷", async () => {
    const { transport } = createFakeTransport();
    const api = createEventsApi(transport);
    let received: JsonValue | ArrayBuffer | null = null;
    await api.on({
      event: "bin",
      handler: (context) => {
        received = context.data;
      },
    });
    const payload = new Uint8Array([9, 8, 7]).buffer;
    api.dispatchPush(
      { event: "bin", sender: "local.beta", data: null, binary: true } as PushFrame,
      payload,
    );
    const value: unknown = received;
    if (!(value instanceof ArrayBuffer)) {
      throw new Error("handler did not receive binary payload");
    }
    expect(new Uint8Array(value)).toEqual(new Uint8Array([9, 8, 7]));
  });

  // 覆盖：宿主保留事件名不能 emit，与前端/服务端校验保持一致
  test("emit 拒绝宿主保留事件名", async () => {
    const { transport, requests } = createFakeTransport();
    const api = createEventsApi(transport);
    await expect(api.emit({ event: "visibility-change" })).rejects.toThrow();
    expect(requests.length).toBe(0);
  });
});

// 宿主保留事件：事件名与载荷类型由 Rust 契约生成，回调 data 按事件名收窄。
describe("宿主事件类型", () => {
  // 覆盖：已知宿主事件命中带载荷类型的重载，未知字符串仍走自定义事件签名。
  test("visibility-change 与 config-change 回调载荷带类型", async () => {
    const { transport } = createFakeTransport();
    const api = createEventsApi(transport);
    const seen: { visible: boolean | null; changedKeys: string[] } = {
      visible: null,
      changedKeys: [],
    };
    await api.on({
      event: "visibility-change",
      handler: (context) => {
        seen.visible = context.data.visible;
      },
    });
    await api.on({
      event: "config-change",
      handler: (context) => {
        seen.changedKeys = context.data.changes;
      },
    });
    api.dispatchPush(pushFrame("visibility-change", "CogX", { visible: true }));
    api.dispatchPush(pushFrame("config-change", "CogX", { changes: ["theme"] }));
    expect(seen.visible).toBe(true);
    expect(seen.changedKeys).toEqual(["theme"]);
  });
});
