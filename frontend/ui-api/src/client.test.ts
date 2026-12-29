// 宿主客户端推送订阅测试：校验按事件名分发、取消订阅与处理器异常隔离。

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import type { HostEventMap } from "./host-events";
import { createHostClient } from "./client";

type Listener = (event: { data?: unknown }) => void;

class FakeWebSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  readyState = FakeWebSocket.CONNECTING;
  binaryType = "blob";
  private listeners: Map<string, Listener[]> = new Map();

  addEventListener(type: string, listener: Listener): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  send(): void {}

  close(): void {
    this.readyState = FakeWebSocket.CLOSED;
  }

  emitPush(frame: { event: string; sender: string; data: unknown; binary: boolean }): void {
    this.emit("message", { data: encodePushFrame(frame) });
  }

  private emit(type: string, event: { data?: unknown }): void {
    for (const listener of this.listeners.get(type) ?? []) {
      listener(event);
    }
  }
}

// 把推送头编码成宿主二进制帧，供假 WebSocket 投递给传输层。
function encodePushFrame(frame: {
  event: string;
  sender: string;
  data: unknown;
  binary: boolean;
}): ArrayBuffer {
  const header = new TextEncoder().encode(JSON.stringify(frame));
  const buffer = new ArrayBuffer(6 + header.length);
  const view = new Uint8Array(buffer);
  view[0] = 1;
  view[1] = 2;
  view[2] = 0;
  view[3] = 0;
  view[4] = header.length >> 8;
  view[5] = header.length & 0xff;
  view.set(header, 6);
  return buffer;
}

const originalWebSocket = globalThis.WebSocket;
const originalDocument = globalThis.document;
const originalHtmlScriptElement = globalThis.HTMLScriptElement;
let socket: FakeWebSocket | null = null;

// 记录最近一次创建的假 WebSocket，供测试投递推送帧。
function captureSocket(instance: FakeWebSocket): void {
  socket = instance;
}

class FakeWebSocketWithCapture extends FakeWebSocket {
  constructor() {
    super();
    captureSocket(this);
  }
}

class FakeScriptElement {
  textContent = "";
}

beforeEach(() => {
  socket = null;
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = FakeWebSocketWithCapture;
  (globalThis as unknown as { HTMLScriptElement: unknown }).HTMLScriptElement = FakeScriptElement;
  const script = new FakeScriptElement();
  script.textContent = JSON.stringify({
    role: "host",
    token: "test-token",
    ws_url: "ws://cogx.localhost/__plugin_api/ws",
  });
  (globalThis as unknown as { document: unknown }).document = {
    getElementById: () => script,
  };
});

afterEach(() => {
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = originalWebSocket;
  (globalThis as unknown as { document: unknown }).document = originalDocument;
  (globalThis as unknown as { HTMLScriptElement: unknown }).HTMLScriptElement =
    originalHtmlScriptElement;
});

describe("createHostClient", () => {
  // 覆盖：按事件名收窄载荷类型，只触发对应事件订阅。
  test("按事件名分发推送", () => {
    const client = createHostClient();
    expect(client).not.toBeNull();
    if (client === null || socket === null) {
      return;
    }
    const received: string[] = [];
    const unsubscribe = client.onPush("language-changed", (data) => {
      const payload: HostEventMap["language-changed"] = data;
      received.push(payload.language);
    });
    socket.emitPush({
      event: "language-changed",
      sender: "CogX",
      data: { language: "en" },
      binary: false,
    });
    socket.emitPush({
      event: "unknown-event",
      sender: "CogX",
      data: {},
      binary: false,
    });
    expect(received).toEqual(["en"]);

    unsubscribe();
    unsubscribe();
    socket.emitPush({
      event: "language-changed",
      sender: "CogX",
      data: { language: "zh-cn" },
      binary: false,
    });
    expect(received).toEqual(["en"]);
    client.dispose();
  });

  // 覆盖：某个处理器抛错不影响同一事件的其他处理器。
  test("处理器异常隔离", () => {
    const client = createHostClient();
    expect(client).not.toBeNull();
    if (client === null || socket === null) {
      return;
    }
    const received: string[] = [];
    const originalError = console.error;
    console.error = () => {};
    try {
      client.onPush("language-changed", () => {
        throw new Error("boom");
      });
      client.onPush("language-changed", (data) => {
        received.push(data.language);
      });
      socket.emitPush({
        event: "language-changed",
        sender: "CogX",
        data: { language: "en" },
        binary: false,
      });
    } finally {
      console.error = originalError;
    }
    expect(received).toEqual(["en"]);
    client.dispose();
  });
});
