// 宿主 API 根对象单元测试：校验推送事件映射与多处理器共存。

import { describe, expect, test } from "bun:test";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import { createHostApi } from "@cogx/host-api/host";
import { createFakeTransport } from "@cogx/host-api/test-support";

describe("createHostApi", () => {
  // 覆盖：推送帧映射为事件名与数据回调。
  test("推送事件映射", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const received: Array<{ event: string; workspace: unknown }> = [];
    api.onPush((event, data) => {
      const record = typeof data === "object" && data !== null && !Array.isArray(data) ? data : {};
      received.push({ event, workspace: record["workspace_id"] });
    });
    emitPush({
      event: "plugins-changed",
      sender: "CogX",
      data: { workspace_id: "w-00" },
    } as unknown as PushFrame);
    expect(received).toEqual([{ event: "plugins-changed", workspace: "w-00" }]);
  });

  // 覆盖：多个推送处理器同时收到同一事件。
  test("多推送处理器共存", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const first: string[] = [];
    const second: string[] = [];
    api.onPush((event) => {
      first.push(event);
    });
    api.onPush((event) => {
      second.push(event);
    });
    emitPush({
      event: "language-changed",
      sender: "CogX",
      data: { language: "en" },
    } as unknown as PushFrame);
    expect(first).toEqual(["language-changed"]);
    expect(second).toEqual(["language-changed"]);
  });
});
