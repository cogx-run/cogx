// 宿主 API 根对象单元测试：校验推送事件过滤、取消订阅与异常隔离。

import { describe, expect, test } from "bun:test";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import { createHostApi } from "./host";
import { createFakeTransport } from "./test-support";

// 构造一条宿主推送帧。
function pushFrame(event: string, data: unknown): PushFrame {
  return { event, sender: "CogX", data, binary: false } as unknown as PushFrame;
}

describe("createHostApi", () => {
  // 覆盖：已知推送事件映射为事件名与数据回调。
  test("推送事件映射", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const received: Array<{ event: string; workspace: unknown }> = [];
    api.onPush((event, data) => {
      const record = typeof data === "object" && data !== null && !Array.isArray(data) ? data : {};
      received.push({ event, workspace: record["workspace_id"] });
    });
    emitPush(pushFrame("plugins-changed", { workspace_id: "w-00" }));
    expect(received).toEqual([{ event: "plugins-changed", workspace: "w-00" }]);
  });

  // 覆盖：未知事件被忽略，多个处理器共存且取消订阅只移除目标处理器。
  test("事件白名单与取消订阅", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const first: string[] = [];
    const second: string[] = [];
    const unsubscribe = api.onPush((event) => {
      first.push(event);
    });
    api.onPush((event) => {
      second.push(event);
    });
    emitPush(pushFrame("unknown-event", {}));
    expect(first).toEqual([]);
    expect(second).toEqual([]);
    emitPush(pushFrame("language-changed", { language: "en" }));
    expect(first).toEqual(["language-changed"]);
    expect(second).toEqual(["language-changed"]);
    unsubscribe();
    unsubscribe();
    emitPush(pushFrame("language-changed", { language: "zh-cn" }));
    expect(first).toEqual(["language-changed"]);
    expect(second).toEqual(["language-changed", "language-changed"]);
  });

  // 覆盖：某个处理器抛错不影响后续处理器接收同一事件。
  test("处理器异常隔离", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const received: string[] = [];
    const originalError = console.error;
    console.error = () => {};
    try {
      api.onPush(() => {
        throw new Error("boom");
      });
      api.onPush((event) => {
        received.push(event);
      });
      emitPush(pushFrame("language-changed", { language: "en" }));
    } finally {
      console.error = originalError;
    }
    expect(received).toEqual(["language-changed"]);
  });
});
