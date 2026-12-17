import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import type { PushFrame } from "@shared/types/PushFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { CogxApiError } from "@src/api/error";
import { createWsTransport } from "@src/transport/ws";
import { computeReconnectDelay } from "@src/transport/ws";

type Listener = (event: { data?: unknown }) => void;

class FakeWebSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  static instances: FakeWebSocket[] = [];

  readonly url: string;
  readyState = FakeWebSocket.CONNECTING;
  sent: string[] = [];
  failSend = false;
  private listeners: Map<string, Listener[]> = new Map();

  constructor(url: string) {
    this.url = url;
    FakeWebSocket.instances.push(this);
  }

  addEventListener(type: string, listener: Listener): void {
    const existing = this.listeners.get(type);
    if (existing) {
      existing.push(listener);
      return;
    }
    this.listeners.set(type, [listener]);
  }

  send(data: string): void {
    if (this.failSend) {
      throw new Error("send failed");
    }
    if (this.readyState !== FakeWebSocket.OPEN) {
      throw new Error("socket not open");
    }
    this.sent.push(data);
  }

  close(): void {
    this.readyState = FakeWebSocket.CLOSED;
    this.emit("close", {});
  }

  emitOpen(): void {
    this.readyState = FakeWebSocket.OPEN;
    this.emit("open", {});
  }

  emitMessage(data: unknown): void {
    this.emit("message", { data });
  }

  emitClose(): void {
    this.readyState = FakeWebSocket.CLOSED;
    this.emit("close", {});
  }

  private emit(type: string, event: { data?: unknown }): void {
    const list = this.listeners.get(type) ?? [];
    for (const listener of list) {
      listener(event);
    }
  }

  static latest(): FakeWebSocket {
    const item = FakeWebSocket.instances[FakeWebSocket.instances.length - 1];
    if (!item) {
      throw new Error("no fake websocket created");
    }
    return item;
  }
}

const originalWebSocket = globalThis.WebSocket;

function installFakeWebSocket(): void {
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = FakeWebSocket;
}

function restoreWebSocket(): void {
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = originalWebSocket;
}

async function flushMicrotasks(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
}

async function expectApiError(promise: Promise<unknown>, code: string): Promise<void> {
  let caught: unknown = null;
  try {
    await promise;
  } catch (error) {
    caught = error;
  }
  expect(caught).not.toBeNull();
  expect(caught).toBeInstanceOf(Error);
  expect((caught as CogxApiError).code).toBe(code);
}

describe("computeReconnectDelay", () => {
  test("200ms 起步翻倍并叠加 ±20% 抖动", () => {
    expect(computeReconnectDelay(0, 0)).toBe(160);
    expect(computeReconnectDelay(0, 0.5)).toBe(200);
    expect(computeReconnectDelay(0, 1)).toBe(240);
    expect(computeReconnectDelay(1, 0.5)).toBe(400);
    expect(computeReconnectDelay(2, 0.5)).toBe(800);
  });

  test("负数或非法尝试次数按首次处理，随机数夹在 0-1", () => {
    expect(computeReconnectDelay(-3, 0.5)).toBe(200);
    expect(computeReconnectDelay(0, -1)).toBe(160);
    expect(computeReconnectDelay(0, 2)).toBe(240);
    expect(computeReconnectDelay(0, Number.NaN)).toBe(200);
  });

  test("最终延迟不超过 5 秒上限", () => {
    expect(computeReconnectDelay(5, 0.5)).toBe(5000);
    expect(computeReconnectDelay(100, 1)).toBe(5000);
  });
});

describe("createWsTransport", () => {
  beforeEach(() => {
    FakeWebSocket.instances = [];
    installFakeWebSocket();
  });

  afterEach(() => {
    restoreWebSocket();
  });

  test("连接打开前后的请求都能发送并匹配响应 id", async () => {
    const transport = createWsTransport({
      token: "token-1",
      ws_url: "ws://cogx.localhost:1/__cogxapi/ws",
    });
    transport.start();
    const socket = FakeWebSocket.latest();
    expect(socket.url).toBe("ws://cogx.localhost:1/__cogxapi/ws");
    let opened = 0;
    transport.addOnOpen(() => {
      opened += 1;
    });
    const pending = transport.request("internal.ready", {});
    socket.emitOpen();
    await flushMicrotasks();
    expect(opened).toBe(1);
    expect(socket.sent).toHaveLength(1);
    const sent = JSON.parse(socket.sent[0]) as Record<string, unknown>;
    expect(sent).toEqual({ id: 1, token: "token-1", method: "internal.ready", params: {} });
    // 未知 id 响应被忽略
    socket.emitMessage(JSON.stringify({ id: 99, ok: true, result: {} }));
    socket.emitMessage(JSON.stringify({ id: 1, ok: true, result: { ok: true } }));
    expect(await pending).toEqual({ ok: true });
    const second = transport.request("events.off", { id: 2 });
    expect(socket.sent).toHaveLength(2);
    socket.emitMessage(JSON.stringify({ id: 2, ok: true, result: { ok: true } }));
    expect(await second).toEqual({ ok: true });
    transport.dispose();
  });

  test("错误响应映射 code、message 与 actionUrl", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const pluginError = transport.request("events.emit", { event: "x" });
    socket.emitMessage(
      JSON.stringify({
        id: 1,
        ok: false,
        error: { code: "PERMISSION_DENIED", message: "denied", action_url: "cogx://settings" },
      }),
    );
    await expectApiError(pluginError, "PERMISSION_DENIED");
    const hostError = transport.request("events.emit", { event: "x" });
    socket.emitMessage(
      JSON.stringify({
        id: 2,
        ok: false,
        error: { code: "NOT_SUPPORTED", message: "nope" },
      }),
    );
    await expectApiError(hostError, "NOT_SUPPORTED");
    transport.dispose();
  });

  test("推送帧交给推送处理器，非法帧被忽略", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const pushes: PushFrame[] = [];
    transport.setPushHandler((frame) => {
      pushes.push(frame);
    });
    const original = console.error;
    const logged: unknown[] = [];
    console.error = (...args: unknown[]) => {
      logged.push(args);
    };
    try {
      socket.emitMessage(JSON.stringify({ event: "ping", sender: "local.beta", data: { n: 1 } }));
      socket.emitMessage("{oops");
      socket.emitMessage("null");
      socket.emitMessage(JSON.stringify({ id: 1, ok: true }));
      socket.emitMessage(JSON.stringify({ event: "ping" }));
    } finally {
      console.error = original;
    }
    expect(pushes).toEqual([
      { event: "ping", sender: "local.beta", data: { n: 1 } },
    ] as PushFrame[]);
    expect(logged.length).toBe(4);
    transport.dispose();
  });

  test("序列化失败归为 INVALID_ARGUMENT 且不发送", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const badParams = { event: "x", data: BigInt(1) } as unknown as JsonValue;
    await expectApiError(transport.request("events.emit", badParams), "INVALID_ARGUMENT");
    expect(socket.sent).toHaveLength(0);
    const ok = transport.request("events.emit", { event: "y" });
    expect(socket.sent).toHaveLength(1);
    socket.emitMessage(JSON.stringify({ id: 2, ok: true, result: { ok: true } }));
    expect(await ok).toEqual({ ok: true });
    transport.dispose();
  });

  test("发送失败归为 DISCONNECTED 并清理 pending", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    socket.failSend = true;
    await expectApiError(transport.request("events.emit", { event: "x" }), "DISCONNECTED");
    socket.failSend = false;
    const ok = transport.request("events.emit", { event: "y" });
    socket.emitMessage(JSON.stringify({ id: 2, ok: true, result: { ok: true } }));
    expect(await ok).toEqual({ ok: true });
    transport.dispose();
  });

  test("连接断开时在途请求 rejected DISCONNECTED", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const pending = transport.request("events.emit", { event: "x" });
    socket.emitClose();
    await expectApiError(pending, "DISCONNECTED");
    transport.dispose();
  });

  test("dispose 拒绝等待连接的请求", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const pending = transport.request("internal.ready", {});
    transport.dispose();
    await expectApiError(pending, "DISCONNECTED");
  });

  test("请求超时返回 TIMEOUT 并清理 pending", async () => {
    const transport = createWsTransport({
      token: "t",
      ws_url: "ws://host/ws",
      request_timeout_ms: 20,
    });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const timedOut = transport.request("events.emit", { event: "x" });
    await expectApiError(timedOut, "TIMEOUT");
    // 超时后迟到响应被忽略，下一个请求 id 正常递增
    socket.emitMessage(JSON.stringify({ id: 1, ok: true, result: { ok: true } }));
    const next = transport.request("events.emit", { event: "y" });
    socket.emitMessage(JSON.stringify({ id: 2, ok: true, result: { ok: true } }));
    expect(await next).toEqual({ ok: true });
    transport.dispose();
  });

  test("旧连接延迟事件不影响新连接上的在途请求", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const first = FakeWebSocket.latest();
    first.emitOpen();
    first.emitClose();
    await new Promise<void>((resolve) => {
      setTimeout(resolve, 300);
    });
    const second = FakeWebSocket.latest();
    expect(second).not.toBe(first);
    second.emitOpen();
    const pending = transport.request("events.emit", { event: "x" });
    first.emitClose();
    first.emitMessage(JSON.stringify({ id: 1, ok: true, result: { stale: true } }));
    second.emitMessage(JSON.stringify({ id: 1, ok: true, result: { ok: true } }));
    expect(await pending).toEqual({ ok: true });
    transport.dispose();
  });
});
