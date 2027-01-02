// events API 测试共享辅助：假传输、错误断言与推送帧构造，供同目录测试文件复用。

import { expect } from "bun:test";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { CogxApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

export interface RecordedRequest {
  method: string;
  params: JsonValue;
}

export interface FakeTransportResult {
  transport: PluginTransport;
  requests: RecordedRequest[];
}

// 从 events 参数里取出订阅 id，供假宿主回执使用。
export function readParamId(params: JsonValue): number | null {
  if (typeof params !== "object" || params === null || Array.isArray(params)) {
    return null;
  }
  const id = params["id"];
  return typeof id === "number" ? id : null;
}

// 构造最小插件传输实现；可按方法定制返回值或抛错。
export function createFakeTransport(
  handler?: (method: string, params: JsonValue) => Promise<JsonValue>,
): FakeTransportResult {
  const requests: RecordedRequest[] = [];
  const transport: PluginTransport = {
    start(): void {},
    dispose(): void {},
    addOnOpen() {
      return () => {};
    },
    setPushHandler(): void {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      requests.push({ method, params });
      if (handler) {
        const custom = await handler(method, params);
        return custom as unknown as T;
      }
      if (method === "events.on") {
        const id = readParamId(params);
        if (id !== null) {
          return { id } as unknown as T;
        }
      }
      return { ok: true } as unknown as T;
    },
    async requestWithPayload<T = JsonValue>() {
      return { result: { ok: true } as unknown as T, payload: null };
    },
    async requestBinary<T = JsonValue>() {
      return { ok: true } as unknown as T;
    },
    async requestWithPayloadBinary<T = JsonValue>() {
      return { result: { ok: true } as unknown as T, payload: null };
    },
  };
  return { transport, requests };
}

// 断言 promise 抛出指定错误码的 CogxApiError。
export async function expectApiError(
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

// 构造宿主推送帧，字段与契约一致。
export function pushFrame(event: string, sender: string | null, data: JsonValue): PushFrame {
  return { event, sender, data } as PushFrame;
}
