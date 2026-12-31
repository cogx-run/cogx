// 宿主 WS 传输适配器单元测试：覆盖连接握手、二进制请求、推送分发与错误映射。

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { HostApiError } from "./error";
import {
  FRAME_KIND_PUSH,
  FRAME_KIND_RESPONSE,
  decodeBinaryFrame,
  encodeBinaryFrame,
} from "@cogx/shared/protocol/frame";
import { createHostTransport } from "./transport";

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
  private listeners: Map<string, Listener[]> = new Map();

  constructor(url: string) {
    this.url = url;
    FakeWebSocket.instances.push(this);
  }

  addEventListener(type: string, listener: Listener): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  send(data: ArrayBuffer): void {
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

  private emit(type: string, event: { data?: unknown }): void {
    for (const listener of this.listeners.get(type) ?? []) {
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

beforeEach(() => {
  FakeWebSocket.instances = [];
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = FakeWebSocket;
});

afterEach(() => {
  (globalThis as unknown as { WebSocket: unknown }).WebSocket = originalWebSocket;
});

async function expectHostError(promise: Promise<unknown>, code: string): Promise<void> {
  let caught: unknown = null;
  try {
    await promise;
  } catch (error) {
    caught = error;
  }
  expect(caught).not.toBeNull();
  expect((caught as HostApiError).code).toBe(code);
}

describe("createHostTransport", () => {
  // 覆盖：连接打开后发送请求帧并解包响应；宿主错误不带 actionUrl
  test("发送二进制请求并解包响应", async () => {
    const transport = createHostTransport({
      token: "host-token",
      ws_url: "ws://cogx.localhost/__plugin_api/ws",
    });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    const pending = transport.request("settings.get");
    const sent = socket.sent[0];
    const decoded = decodeBinaryFrame(sent);
    expect(decoded).not.toBeNull();
    if (decoded === null) {
      return;
    }
    const header = JSON.parse(decoded.headerText) as Record<string, unknown>;
    expect(header).toMatchObject({
      id: 1,
      token: "host-token",
      event: "settings.get",
      data: {},
    });
    socket.emitMessage(
      encodeBinaryFrame(
        FRAME_KIND_RESPONSE,
        JSON.stringify({ id: 1, ok: true, data: { value: 7 } }),
      ),
    );
    const result = (await pending) as unknown as { value: number };
    expect(result).toEqual({ value: 7 });

    const rejected = transport.request("workspace.list");
    const errorFrame = decodeBinaryFrame(socket.sent[1]);
    if (errorFrame !== null) {
      const errorHeader = JSON.parse(errorFrame.headerText) as Record<string, unknown>;
      socket.emitMessage(
        encodeBinaryFrame(
          FRAME_KIND_RESPONSE,
          JSON.stringify({
            id: errorHeader["id"],
            ok: false,
            error: { code: "NOT_FOUND", message: "missing" },
          }),
        ),
      );
    }
    await expectHostError(rejected, "NOT_FOUND");
    transport.dispose();
  });

  // 覆盖：推送帧交给推送处理函数，dispose 拒绝在途请求
  test("分发推送并处理 dispose", async () => {
    const transport = createHostTransport({
      token: "host-token",
      ws_url: "ws://cogx.localhost/__plugin_api/ws",
    });
    const pushes: PushFrame[] = [];
    transport.setPushHandler((frame) => {
      pushes.push(frame);
    });
    transport.start();
    const socket = FakeWebSocket.latest();
    socket.emitOpen();
    socket.emitMessage(
      encodeBinaryFrame(
        FRAME_KIND_PUSH,
        JSON.stringify({
          event: "view.settings_requested",
          sender: "CogX",
          data: { panel: "config" },
        }),
      ),
    );
    expect(pushes).toHaveLength(1);
    expect(pushes[0].event).toBe("view.settings_requested");

    const pending = transport.request("workspace.list");
    transport.dispose();
    await expectHostError(pending, "DISCONNECTED");
  });
});
