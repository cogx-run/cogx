// storage API 单元测试：覆盖内容序列化、文本/二进制通道、字段映射与错误透传。

import { describe, expect, test } from "bun:test";

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { CogxApiError } from "@src/api/error";
import { createApiError } from "@src/api/error";
import { serializeFileContent } from "@src/api/files";
import { createStorageApi } from "@src/api/storage";
import type { PluginTransport } from "@src/transport/types";

interface RecordedCall {
  kind: "request" | "binary" | "withPayload";
  method: string;
  params: JsonValue;
  payload?: ArrayBuffer;
}

function createFakeTransport(
  responder: (method: string, params: JsonValue) => Promise<JsonValue>,
): { transport: PluginTransport; calls: RecordedCall[] } {
  const calls: RecordedCall[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ kind: "request", method, params });
      return (await responder(method, params)) as T;
    },
    async requestWithPayload<T = JsonValue>(
      method: string,
      params: JsonValue,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      calls.push({ kind: "withPayload", method, params });
      const result = (await responder(method, params)) as T;
      if (method === "storage.read") {
        return { result, payload: new Uint8Array([9, 8, 7]).buffer };
      }
      return { result, payload: null };
    },
    async requestBinary<T = JsonValue>(
      method: string,
      params: JsonValue,
      payload: ArrayBuffer,
    ): Promise<T> {
      calls.push({ kind: "binary", method, params, payload });
      return (await responder(method, params)) as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(
      method: string,
      params: JsonValue,
      payload: ArrayBuffer,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      calls.push({ kind: "binary", method, params, payload });
      return { result: (await responder(method, params)) as T, payload: null };
    },
    addOnOpen() {},
    setPushHandler() {},
  };
  return { transport, calls };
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
  expect((caught as CogxApiError).code).toBe(code);
}

// 文本内容序列化规则：字符串原样保留，其他值转 JSON 文本。
describe("serializeFileContent", () => {
  // 覆盖：字符串原样保留，其余可序列化值转 JSON 文本
  test("字符串原样保留，其余可序列化值转 JSON 文本", () => {
    expect(serializeFileContent("42")).toBe("42");
    expect(serializeFileContent(42)).toBe("42");
    expect(serializeFileContent(null)).toBe("null");
    expect(serializeFileContent({ a: 1 })).toBe('{"a":1}');
    expect(serializeFileContent([1, 2])).toBe("[1,2]");
    expect(serializeFileContent(undefined)).toBeNull();
    const circular: Record<string, unknown> = {};
    circular["self"] = circular;
    expect(serializeFileContent(circular)).toBeNull();
  });
});

// storage 五方法：按内容类型选择普通请求或二进制帧，并映射 snake_case 字段。
describe("createStorageApi", () => {
  // 覆盖：文本读取与写入走普通请求
  test("文本读取与写入走普通请求", async () => {
    const { transport, calls } = createFakeTransport(async (method): Promise<JsonValue> => {
      if (method === "storage.read") {
        return { content: "hello" };
      }
      return { ok: true };
    });
    const storage = createStorageApi(transport);
    expect(await storage.read({ path: "notes/a" })).toEqual({ content: "hello" });
    expect(await storage.write({ path: "notes/a", content: { count: 1 } })).toEqual({
      ok: true,
    });
    expect(calls[0]).toEqual({
      kind: "request",
      method: "storage.read",
      params: { path: "notes/a" },
    });
    expect(calls[1]).toEqual({
      kind: "request",
      method: "storage.write",
      params: { path: "notes/a", content: '{"count":1}' },
    });
  });

  // 覆盖：二进制读取拿到原始载荷，二进制写入走二进制请求
  test("二进制读取拿到原始载荷，二进制写入走二进制请求", async () => {
    const { transport, calls } = createFakeTransport(async () => ({ ok: true }));
    const storage = createStorageApi(transport);
    const readResult = await storage.read({ path: "saves/slot1", responseType: "binary" });
    expect(Array.from(new Uint8Array(readResult.content))).toEqual([9, 8, 7]);
    expect(calls[0]).toEqual({
      kind: "withPayload",
      method: "storage.read",
      params: { path: "saves/slot1", response_type: "binary" },
    });
    const payload = new Uint8Array([1, 2, 3]).buffer;
    expect(await storage.write({ path: "saves/slot1", content: payload })).toEqual({ ok: true });
    expect(calls[1]?.kind).toBe("binary");
    expect(calls[1]?.params).toEqual({ path: "saves/slot1", content_type: "binary" });
    expect(Array.from(new Uint8Array(calls[1]?.payload ?? new ArrayBuffer(0)))).toEqual([1, 2, 3]);
  });

  // 覆盖：列表把 wire 的 is_directory 映射为 isDirectory
  test("列表把 wire 的 is_directory 映射为 isDirectory", async () => {
    const { transport } = createFakeTransport(async () => ({
      entries: [
        { path: "a.txt", is_directory: false, size: 2, modified: 100 },
        { path: "saves", is_directory: true, size: null, modified: null },
      ],
      truncated: false,
    }));
    const storage = createStorageApi(transport);
    expect(await storage.list({ path: "" })).toEqual({
      entries: [
        { path: "a.txt", isDirectory: false, size: 2, modified: 100 },
        { path: "saves", isDirectory: true, size: null, modified: null },
      ],
      truncated: false,
    });
  });

  // 覆盖：删除与用量查询
  test("删除与用量查询", async () => {
    const { transport, calls } = createFakeTransport(async (method): Promise<JsonValue> => {
      if (method === "storage.usage") {
        return { used: 6, quota: 1024 };
      }
      return { ok: true };
    });
    const storage = createStorageApi(transport);
    expect(await storage.delete({ path: "saves" })).toEqual({ ok: true });
    expect(await storage.usage()).toEqual({ used: 6, quota: 1024 });
    expect(calls[0]?.method).toBe("storage.delete");
    expect(calls[1]?.method).toBe("storage.usage");
  });

  // 覆盖：非法路径与不可序列化内容抛 INVALID_ARGUMENT
  test("非法路径与不可序列化内容抛 INVALID_ARGUMENT", async () => {
    const { transport } = createFakeTransport(async () => ({ ok: true }));
    const storage = createStorageApi(transport);
    await expectApiError(storage.read({ path: 1 as unknown as string }), "INVALID_ARGUMENT");
    await expectApiError(
      storage.write({ path: "a", content: undefined as never }),
      "INVALID_ARGUMENT",
    );
  });

  // 覆盖：宿主错误原样透传，二进制响应缺载荷报 INTERNAL
  test("宿主错误原样透传，二进制响应缺载荷报 INTERNAL", async () => {
    const { transport } = createFakeTransport(async () => {
      throw createApiError("TOO_LARGE", "存储配额已满");
    });
    const storage = createStorageApi(transport);
    await expectApiError(storage.write({ path: "a", content: "x" }), "TOO_LARGE");

    const broken: PluginTransport = {
      start() {},
      dispose() {},
      request: async () => ({ ok: true }) as never,
      async requestWithPayload<T = JsonValue>(): Promise<{
        result: T;
        payload: ArrayBuffer | null;
      }> {
        return { result: { byte_length: 1 } as unknown as T, payload: null };
      },
      requestBinary: async () => ({ ok: true }) as never,
      requestWithPayloadBinary: async () => ({ result: {} as never, payload: null }),
      addOnOpen() {},
      setPushHandler() {},
    };
    const brokenStorage = createStorageApi(broken);
    await expectApiError(brokenStorage.read({ path: "a", responseType: "binary" }), "INTERNAL");
  });
});
