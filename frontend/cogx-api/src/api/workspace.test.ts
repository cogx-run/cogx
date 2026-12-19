// workspace API 单元测试：覆盖与 storage 同形的读写列删、命名空间与错误透传。

import { describe, expect, test } from "bun:test";

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { CogxApiError } from "@src/api/error";
import { createApiError } from "@src/api/error";
import { createWorkspaceApi } from "@src/api/workspace";
import type { PluginTransport } from "@src/transport/types";

interface RecordedCall {
  kind: "request" | "binary" | "withPayload";
  method: string;
  params: JsonValue;
  payload?: ArrayBuffer;
}

// 构造记录请求参数的假传输层。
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
      return { result, payload: new Uint8Array([4, 5, 6]).buffer };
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

// 覆盖：文本/二进制读写与列表、删除都走 workspace 命名空间。
describe("createWorkspaceApi", () => {
  // 覆盖：文本读写与 JSON 内容序列化
  test("文本读写走 workspace 命名空间", async () => {
    const { transport, calls } = createFakeTransport(async (method): Promise<JsonValue> => {
      if (method === "workspace.read") {
        return { content: "hello" };
      }
      return { ok: true };
    });
    const workspace = createWorkspaceApi(transport);
    expect(await workspace.read({ path: "notes/a.txt" })).toEqual({ content: "hello" });
    expect(await workspace.write({ path: "notes/a.txt", content: { done: true } })).toEqual({
      ok: true,
    });
    expect(calls[0]).toEqual({
      kind: "request",
      method: "workspace.read",
      params: { path: "notes/a.txt" },
    });
    expect(calls[1]).toEqual({
      kind: "request",
      method: "workspace.write",
      params: { path: "notes/a.txt", content: '{"done":true}' },
    });
  });

  // 覆盖：二进制读取拿到载荷，二进制写入走 requestBinary
  test("二进制读写走载荷通道", async () => {
    const { transport, calls } = createFakeTransport(async () => ({ ok: true }));
    const workspace = createWorkspaceApi(transport);
    const readResult = await workspace.read({ path: "a.bin", responseType: "binary" });
    expect(Array.from(new Uint8Array(readResult.content))).toEqual([4, 5, 6]);
    expect(calls[0]).toEqual({
      kind: "withPayload",
      method: "workspace.read",
      params: { path: "a.bin", response_type: "binary" },
    });
    const payload = new Uint8Array([1, 2]).buffer;
    expect(await workspace.write({ path: "a.bin", content: payload })).toEqual({ ok: true });
    expect(calls[1]).toEqual({
      kind: "binary",
      method: "workspace.write",
      params: { path: "a.bin", content_type: "binary" },
      payload,
    });
  });

  // 覆盖：列表把 wire 的 is_directory 映射为 isDirectory；删除返回 ok
  test("列表映射与删除", async () => {
    const { transport, calls } = createFakeTransport(async (method): Promise<JsonValue> => {
      if (method === "workspace.list") {
        return {
          entries: [
            { path: "notes", is_directory: true, size: null, modified: null },
            { path: "todo.md", is_directory: false, size: 3, modified: 100 },
          ],
          truncated: false,
        };
      }
      return { ok: true };
    });
    const workspace = createWorkspaceApi(transport);
    expect(await workspace.list({ path: "" })).toEqual({
      entries: [
        { path: "notes", isDirectory: true, size: null, modified: null },
        { path: "todo.md", isDirectory: false, size: 3, modified: 100 },
      ],
      truncated: false,
    });
    expect(await workspace.delete({ path: "todo.md" })).toEqual({ ok: true });
    expect(calls[1]?.method).toBe("workspace.delete");
    expect(calls[1]?.params).toEqual({ path: "todo.md" });
  });

  // 覆盖：宿主 PERMISSION_DENIED 透传，保留 code 与 actionUrl
  test("权限拒绝错误保留 code 与 actionUrl", async () => {
    const { transport } = createFakeTransport(async () => {
      throw createApiError(
        "PERMISSION_DENIED",
        "workspace read permission denied",
        "cogx://settings/open?panel=permissions",
      );
    });
    const workspace = createWorkspaceApi(transport);
    let caught: unknown = null;
    try {
      await workspace.read({ path: "secret.txt" });
    } catch (error) {
      caught = error;
    }
    expect(caught).not.toBeNull();
    const apiError = caught as CogxApiError;
    expect(apiError.code).toBe("PERMISSION_DENIED");
    expect(apiError.actionUrl).toBe("cogx://settings/open?panel=permissions");
  });

  // 覆盖：非法路径与不可序列化内容抛 INVALID_ARGUMENT
  test("非法路径与不可序列化内容抛 INVALID_ARGUMENT", async () => {
    const { transport } = createFakeTransport(async () => ({ ok: true }));
    const workspace = createWorkspaceApi(transport);
    let code = "";
    try {
      await workspace.list({ path: 1 as unknown as string });
    } catch (error) {
      code = (error as CogxApiError).code;
    }
    expect(code).toBe("INVALID_ARGUMENT");
    let writeCode = "";
    try {
      await workspace.write({ path: "a", content: undefined });
    } catch (error) {
      writeCode = (error as CogxApiError).code;
    }
    expect(writeCode).toBe("INVALID_ARGUMENT");
  });
});
