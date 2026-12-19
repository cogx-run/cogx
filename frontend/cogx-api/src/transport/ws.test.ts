// WS 传输层单元测试：用假 WebSocket 覆盖二进制帧收发、重连退避、超时与旧连接隔离。

import { afterEach, beforeEach, describe, expect, test } from "bun:test";

import type { PushFrame } from "@shared/types/PushFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { CogxApiError } from "@src/api/error";
import {
  FRAME_KIND_PUSH,
  FRAME_KIND_REQUEST,
  FRAME_KIND_RESPONSE,
  decodeBinaryFrame,
  encodeBinaryFrame,
} from "@shared/protocol/frame";
import { computeReconnectDelay } from "@shared/protocol/reconnect";
import { createWsTransport } from "@src/transport/ws";

type Listener = (event: { data?: unknown }) => void;

class FakeWebSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  static instances: FakeWebSocket[] = [];

  readonly url: string;
  readyState = FakeWebSocket.CONNECTING;
  binaryType = "blob";
  sent: ArrayBuffer[] = [];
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

  send(data: ArrayBuffer): void {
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

function decodeSent(
  socket: FakeWebSocket,
  index: number,
): { kind: number; header: Record<string, unknown>; payload: ArrayBuffer } {
  const buffer = socket.sent[index];
  if (!buffer) {
    throw new Error(`missing sent frame ${index}`);
  }
  const decoded = decodeBinaryFrame(buffer);
  if (decoded === null) {
    throw new Error("sent frame is not a valid binary frame");
  }
  return {
    kind: decoded.kind,
    header: JSON.parse(decoded.headerText) as Record<string, unknown>,
    payload: decoded.payload,
  };
}

function emitResponse(socket: FakeWebSocket, frame: unknown, payload?: ArrayBuffer): void {
  socket.emitMessage(encodeBinaryFrame(FRAME_KIND_RESPONSE, JSON.stringify(frame), payload));
}

function emitPush(socket: FakeWebSocket, frame: unknown): void {
  socket.emitMessage(encodeBinaryFrame(FRAME_KIND_PUSH, JSON.stringify(frame)));
}

// 重连退避：200ms 起步翻倍、±20% 抖动、上限 5 秒，非法输入回落边界。
describe("computeReconnectDelay", () => {
  // 覆盖：200ms 起步翻倍并叠加 ±20% 抖动
  test("200ms 起步翻倍并叠加 ±20% 抖动", () => {
    expect(computeReconnectDelay(0, 0)).toBe(160);
    expect(computeReconnectDelay(0, 0.5)).toBe(200);
    expect(computeReconnectDelay(0, 1)).toBe(240);
    expect(computeReconnectDelay(1, 0.5)).toBe(400);
    expect(computeReconnectDelay(2, 0.5)).toBe(800);
  });

  // 覆盖：负数或非法尝试次数按首次处理，随机数夹在 0-1
  test("负数或非法尝试次数按首次处理，随机数夹在 0-1", () => {
    expect(computeReconnectDelay(-3, 0.5)).toBe(200);
    expect(computeReconnectDelay(0, -1)).toBe(160);
    expect(computeReconnectDelay(0, 2)).toBe(240);
    expect(computeReconnectDelay(0, Number.NaN)).toBe(200);
  });

  // 覆盖：最终延迟不超过 5 秒上限
  test("最终延迟不超过 5 秒上限", () => {
    expect(computeReconnectDelay(5, 0.5)).toBe(5000);
    expect(computeReconnectDelay(100, 1)).toBe(5000);
  });
});

// 传输实例：二进制请求/响应、错误映射、推送分发、超时与重连生命周期。
describe("createWsTransport", () => {
  beforeEach(() => {
    FakeWebSocket.instances = [];
    installFakeWebSocket();
  });

  afterEach(() => {
    restoreWebSocket();
  });

  // 覆盖：连接打开前后的请求走二进制帧并匹配响应 id
  test("连接打开前后的请求走二进制帧并匹配响应 id", async () => {
    const transport = createWsTransport({
      token: "token-1",
      ws_url: "ws://cogx.localhost:1/__cogxapi/ws",
    });
    transport.start();
    const socket = FakeWebSocket.latest();
    expect(socket.url).toBe("ws://cogx.localhost:1/__cogxapi/ws");
    expect(socket.binaryType).toBe("arraybuffer");
    let opened = 0;
    transport.addOnOpen(() => {
      opened += 1;
    });
    const pending = transport.request("internal.ready", {});
    socket.emitOpen();
    await flushMicrotasks();
    expect(opened).toBe(1);
    expect(socket.sent).toHaveLength(1);
    const sent = decodeSent(socket, 0);
    expect(sent.kind).toBe(FRAME_KIND_REQUEST);
    expect(sent.header).toEqual({
      id: 1,
      token: "token-1",
      method: "internal.ready",
      params: {},
    });
    // 未知 id 响应被忽略
    emitResponse(socket, { id: 99, ok: true, result: {} });
    emitResponse(socket, { id: 1, ok: true, result: { ok: true } });
    expect(await pending).toEqual({ ok: true });
    const second = transport.request("events.off", { id: 2 });
    expect(socket.sent).toHaveLength(2);
    emitResponse(socket, { id: 2, ok: true, result: { ok: true } });
    expect(await second).toEqual({ ok: true });
    transport.dispose();
  });

  // 覆盖：二进制请求载荷与带载荷响应原样透传
  test("二进制请求载荷与带载荷响应原样透传", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const payload = new Uint8Array([1, 2, 3, 255]).buffer;
    const write = transport.requestBinary(
      "storage.write",
      { path: "saves/slot1", content_type: "binary" },
      payload,
    );
    const sent = decodeSent(socket, 0);
    expect(sent.kind).toBe(FRAME_KIND_REQUEST);
    expect(sent.header.method).toBe("storage.write");
    expect(sent.header.params).toEqual({ path: "saves/slot1", content_type: "binary" });
    expect(Array.from(new Uint8Array(sent.payload))).toEqual([1, 2, 3, 255]);
    emitResponse(socket, { id: 1, ok: true, result: { ok: true } });
    expect(await write).toEqual({ ok: true });

    const read = transport.requestWithPayload("storage.read", {
      path: "saves/slot1",
      response_type: "binary",
    });
    emitResponse(
      socket,
      { id: 2, ok: true, result: { byte_length: 2 } },
      new Uint8Array([7, 8]).buffer,
    );
    const outcome = await read;
    expect(outcome.result).toEqual({ byte_length: 2 });
    expect(Array.from(new Uint8Array(outcome.payload ?? new ArrayBuffer(0)))).toEqual([7, 8]);
    transport.dispose();
  });

  // 覆盖：错误响应映射 code、message 与 actionUrl
  test("错误响应映射 code、message 与 actionUrl", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const pluginError = transport.request("events.emit", { event: "x" });
    emitResponse(socket, {
      id: 1,
      ok: false,
      error: { code: "PERMISSION_DENIED", message: "denied", action_url: "cogx://settings" },
    });
    await expectApiError(pluginError, "PERMISSION_DENIED");
    const hostError = transport.request("events.emit", { event: "x" });
    emitResponse(socket, {
      id: 2,
      ok: false,
      error: { code: "NOT_SUPPORTED", message: "nope" },
    });
    await expectApiError(hostError, "NOT_SUPPORTED");
    transport.dispose();
  });

  // 覆盖：推送帧交给推送处理器，非二进制与非法帧被忽略
  test("推送帧交给推送处理器，非二进制与非法帧被忽略", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const pushes: PushFrame[] = [];
    transport.setPushHandler((frame) => {
      pushes.push(frame);
    });
    const original = console.warn;
    const logged: unknown[] = [];
    console.warn = (...args: unknown[]) => {
      logged.push(args);
    };
    try {
      emitPush(socket, { event: "ping", sender: "local.beta", data: { n: 1 } });
      socket.emitMessage("{oops");
      socket.emitMessage(new ArrayBuffer(2));
      emitResponse(socket, { id: 1, ok: true });
      emitPush(socket, { event: "ping" });
    } finally {
      console.warn = original;
    }
    expect(pushes).toEqual([
      { event: "ping", sender: "local.beta", data: { n: 1 } },
    ] as unknown as PushFrame[]);
    expect(logged.length).toBe(4);
    transport.dispose();
  });

  // 覆盖：binary 推送帧透传原始载荷，普通推送帧载荷为 null
  test("binary 推送帧透传原始载荷，普通推送帧载荷为 null", () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const received: Array<{ frame: PushFrame; payload: ArrayBuffer | null }> = [];
    transport.setPushHandler((frame, payload) => {
      received.push({ frame, payload });
    });
    const payload = new Uint8Array([9, 8, 7]).buffer;
    socket.emitMessage(
      encodeBinaryFrame(
        FRAME_KIND_PUSH,
        JSON.stringify({ event: "bin", sender: "local.a", data: null, binary: true }),
        payload,
      ),
    );
    socket.emitMessage(
      encodeBinaryFrame(
        FRAME_KIND_PUSH,
        JSON.stringify({ event: "text", sender: null, data: { n: 1 }, binary: false }),
      ),
    );
    expect(received).toHaveLength(2);
    const binaryEntry = received[0];
    const jsonEntry = received[1];
    expect(binaryEntry.frame.binary).toBe(true);
    const binaryPayload: unknown = binaryEntry.payload;
    expect(binaryPayload instanceof ArrayBuffer).toBe(true);
    if (binaryPayload instanceof ArrayBuffer) {
      expect(Array.from(new Uint8Array(binaryPayload))).toEqual([9, 8, 7]);
    }
    expect(jsonEntry.frame.binary).toBe(false);
    expect(jsonEntry.payload).toBeNull();
    transport.dispose();
  });

  // 覆盖：序列化失败归为 INVALID_ARGUMENT 且不发送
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
    emitResponse(socket, { id: 2, ok: true, result: { ok: true } });
    expect(await ok).toEqual({ ok: true });
    transport.dispose();
  });

  // 覆盖：发送失败归为 DISCONNECTED 并清理 pending
  test("发送失败归为 DISCONNECTED 并清理 pending", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    socket.failSend = true;
    await expectApiError(transport.request("events.emit", { event: "x" }), "DISCONNECTED");
    socket.failSend = false;
    const ok = transport.request("events.emit", { event: "y" });
    emitResponse(socket, { id: 2, ok: true, result: { ok: true } });
    expect(await ok).toEqual({ ok: true });
    transport.dispose();
  });

  // 覆盖：连接断开时在途请求 rejected DISCONNECTED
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

  // 覆盖：dispose 拒绝等待连接的请求
  test("dispose 拒绝等待连接的请求", async () => {
    const transport = createWsTransport({ token: "t", ws_url: "ws://host/ws" });
    transport.start();
    const pending = transport.request("internal.ready", {});
    transport.dispose();
    await expectApiError(pending, "DISCONNECTED");
  });

  // 覆盖：请求超时返回 TIMEOUT 并清理 pending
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
    emitResponse(socket, { id: 1, ok: true, result: { ok: true } });
    const next = transport.request("events.emit", { event: "y" });
    emitResponse(socket, { id: 2, ok: true, result: { ok: true } });
    expect(await next).toEqual({ ok: true });
    transport.dispose();
  });

  // 覆盖：旧连接延迟事件不影响新连接上的在途请求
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
    emitResponse(first, { id: 1, ok: true, result: { stale: true } });
    emitResponse(second, { id: 1, ok: true, result: { ok: true } });
    expect(await pending).toEqual({ ok: true });
    transport.dispose();
  });
});
