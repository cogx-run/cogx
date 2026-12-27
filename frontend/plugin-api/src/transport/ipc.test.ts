// IPC 传输层单元测试：覆盖二进制 invoke 收发、私有推送通道顺序、错误映射与清理。

import { describe, expect, test } from "bun:test";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import {
  FRAME_KIND_PUSH,
  FRAME_KIND_RESPONSE,
  decodeBinaryFrame,
  encodeBinaryFrame,
} from "@cogx/shared/protocol/frame";
import type { CogxApiError } from "@src/api/error";
import { createIpcTransport } from "@src/transport/ipc";
import type { TauriIpcBridge } from "@src/transport/ipc";

interface Invocation {
  cmd: string;
  payload: unknown;
}

class FakeBridge implements TauriIpcBridge {
  nextCallbackId = 100;
  callbacks = new Map<number, (message: unknown) => void>();
  invocations: Invocation[] = [];
  responder: ((cmd: string, payload: unknown) => Promise<unknown>) | null = null;

  transformCallback(callback: (message: unknown) => void): number {
    const id = this.nextCallbackId;
    this.nextCallbackId += 1;
    this.callbacks.set(id, callback);
    return id;
  }

  unregisterCallback(id: number): void {
    this.callbacks.delete(id);
  }

  invoke(cmd: string, payload?: unknown): Promise<unknown> {
    this.invocations.push({ cmd, payload });
    if (cmd === "cogx_ipc_open") {
      return Promise.resolve(null);
    }
    if (this.responder === null) {
      return Promise.reject(new Error("no responder"));
    }
    return this.responder(cmd, payload);
  }

  lastCallbackId(): number {
    const ids = Array.from(this.callbacks.keys());
    if (ids.length === 0) {
      throw new Error("no channel callback registered");
    }
    return ids[ids.length - 1];
  }
}

function decodeRequest(payload: unknown): {
  id: number;
  token: string;
  method: string;
  params: JsonValue;
} {
  if (!(payload instanceof ArrayBuffer)) {
    throw new Error("request payload is not ArrayBuffer");
  }
  const decoded = decodeBinaryFrame(payload);
  if (decoded === null) {
    throw new Error("request frame is invalid");
  }
  return JSON.parse(decoded.headerText) as {
    id: number;
    token: string;
    method: string;
    params: JsonValue;
  };
}

function encodeResponse(frame: unknown, payload?: ArrayBuffer | null): ArrayBuffer {
  return encodeBinaryFrame(FRAME_KIND_RESPONSE, JSON.stringify(frame), payload ?? undefined);
}

async function expectApiError(
  promise: Promise<unknown>,
  code: CogxApiError["code"],
): Promise<void> {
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

async function flushMicrotasks(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
}

// IPC 传输：open 握手、二进制请求/响应与推送通道。
describe("createIpcTransport", () => {
  // 覆盖：先登记推送通道，再以二进制帧发送请求并解包响应载荷
  test("登记推送通道并收发二进制帧", async () => {
    const bridge = new FakeBridge();
    bridge.responder = (cmd, payload) => {
      if (cmd !== "cogx_ipc") {
        return Promise.reject(new Error("unexpected command"));
      }
      const request = decodeRequest(payload);
      return Promise.resolve(
        encodeResponse(
          { id: request.id, ok: true, result: { byte_length: 2 } },
          new Uint8Array([7, 8]).buffer,
        ),
      );
    };
    const transport = createIpcTransport({ bridge });
    transport.start();
    const outcome = await transport.requestWithPayload<{ byte_length: number }>(
      "storage.read",
      { path: "saves/slot1", response_type: "binary" },
      500,
    );
    expect(outcome.result).toEqual({ byte_length: 2 });
    expect(Array.from(new Uint8Array(outcome.payload ?? new ArrayBuffer(0)))).toEqual([7, 8]);
    expect(bridge.invocations[0]).toEqual({
      cmd: "cogx_ipc_open",
      payload: { channel: "__CHANNEL__:100" },
    });
    const request = decodeRequest(bridge.invocations[1].payload);
    expect(bridge.invocations[1].cmd).toBe("cogx_ipc");
    expect(request.token).toBe("");
    expect(request.method).toBe("storage.read");
    expect(request.params).toEqual({ path: "saves/slot1", response_type: "binary" });
    transport.dispose();
    expect(bridge.callbacks.size).toBe(0);
  });

  // 覆盖：推送通道按 index 排序并按 binary 标记透传载荷
  test("推送通道按序解码并透传二进制载荷", async () => {
    const bridge = new FakeBridge();
    const transport = createIpcTransport({ bridge });
    transport.start();
    await flushMicrotasks();
    const callbackId = bridge.callbacks.keys().next().value;
    if (callbackId === undefined) {
      throw new Error("channel callback missing");
    }
    const pushes: Array<{ frame: PushFrame; payload: ArrayBuffer | null }> = [];
    transport.setPushHandler((frame, payload) => {
      pushes.push({ frame, payload });
    });
    const binaryFrame = encodeBinaryFrame(
      FRAME_KIND_PUSH,
      JSON.stringify({ event: "bin", sender: "local.a", data: null, binary: true }),
      new Uint8Array([9, 8]).buffer,
    );
    const textFrame = encodeBinaryFrame(
      FRAME_KIND_PUSH,
      JSON.stringify({ event: "text", sender: "CogX", data: { n: 1 }, binary: false }),
    );
    const callback = bridge.callbacks.get(callbackId);
    callback?.({ message: textFrame, index: 1 });
    callback?.({ message: binaryFrame, index: 0 });
    expect(pushes).toHaveLength(2);
    expect(pushes[0].frame.event).toBe("bin");
    expect(pushes[0].frame.binary).toBe(true);
    expect(Array.from(new Uint8Array(pushes[0].payload ?? new ArrayBuffer(0)))).toEqual([9, 8]);
    expect(pushes[1].frame.event).toBe("text");
    expect(pushes[1].payload).toBeNull();
    transport.dispose();
  });

  // 覆盖：错误响应映射 code/message，invoke 拒绝归为 DISCONNECTED
  test("错误响应与 invoke 拒绝映射为标准错误码", async () => {
    const bridge = new FakeBridge();
    bridge.responder = (_cmd, payload) => {
      const request = decodeRequest(payload);
      return Promise.resolve(
        encodeResponse({
          id: request.id,
          ok: false,
          error: {
            code: "PERMISSION_DENIED",
            message: "denied",
          },
        }),
      );
    };
    const transport = createIpcTransport({ bridge });
    await expectApiError(transport.request("fetch", {}), "PERMISSION_DENIED");
    bridge.responder = () => Promise.reject("acl denied");
    await expectApiError(transport.request("fetch", {}), "DISCONNECTED");
    transport.dispose();
  });

  // 覆盖：请求超时返回 TIMEOUT，dispose 拒绝在途请求
  test("超时与 dispose 清理在途请求", async () => {
    const bridge = new FakeBridge();
    bridge.responder = () => new Promise(() => {});
    const transport = createIpcTransport({
      bridge,
      request_timeout_ms: 20,
    });
    await expectApiError(transport.request("events.emit", {}), "TIMEOUT");
    const pending = transport.request("events.emit", {});
    transport.dispose();
    await expectApiError(pending, "DISCONNECTED");
  });

  // 覆盖：Tauri postMessage 回退把原始字节序列化成数字数组，响应与推送都能还原
  test("兼容数字数组形态的二进制响应与推送", async () => {
    const bridge = new FakeBridge();
    bridge.responder = (_cmd, payload) => {
      const request = decodeRequest(payload);
      const encoded = encodeResponse(
        { id: request.id, ok: true, result: { ok: true } },
        new Uint8Array([5, 6]).buffer,
      );
      return Promise.resolve(Array.from(new Uint8Array(encoded)));
    };
    const transport = createIpcTransport({ bridge });
    transport.start();
    const outcome = await transport.requestWithPayload<{ ok: boolean }>("storage.read", {
      path: "a",
      response_type: "binary",
    });
    expect(outcome.result).toEqual({ ok: true });
    expect(Array.from(new Uint8Array(outcome.payload ?? new ArrayBuffer(0)))).toEqual([5, 6]);

    const callbackId = bridge.callbacks.keys().next().value;
    if (callbackId === undefined) {
      throw new Error("channel callback missing");
    }
    const pushes: ArrayBuffer[] = [];
    transport.setPushHandler((_frame, payload) => {
      if (payload !== null) {
        pushes.push(payload);
      }
    });
    const pushFrame = encodeBinaryFrame(
      FRAME_KIND_PUSH,
      JSON.stringify({ event: "bin", sender: "CogX", data: null, binary: true }),
      new Uint8Array([3, 4]).buffer,
    );
    bridge.callbacks.get(callbackId)?.({
      message: Array.from(new Uint8Array(pushFrame)),
      index: 0,
    });
    expect(pushes).toHaveLength(1);
    expect(Array.from(new Uint8Array(pushes[0]))).toEqual([3, 4]);
    transport.dispose();
  });

  // 覆盖：旧的原生脚本求值通道已移除，IPC 传输不再暴露 nativeEval
  test("不再暴露 nativeEval 命令", () => {
    const bridge = new FakeBridge();
    const transport = createIpcTransport({ bridge });
    expect("nativeEval" in transport).toBe(false);
    transport.dispose();
  });
});
