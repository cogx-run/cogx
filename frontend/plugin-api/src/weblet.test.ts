// Weblet 运行时辅助单元测试：覆盖本地相对路径 fetch 的分块读取、路径规整与 404。

import { describe, expect, test } from "bun:test";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { CogxApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";
import { createWebletLocalFetch } from "@src/weblet";

interface RecordedCall {
  method: string;
  params: JsonValue;
  timeout: number | undefined;
}

// 构造按参数返回分块结果的假传输层。
function createFakeTransport(
  responder: (params: JsonValue) => {
    result: Record<string, unknown>;
    payload: ArrayBuffer | null;
  },
): { transport: PluginTransport; calls: RecordedCall[] } {
  const calls: RecordedCall[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>() {
      return {} as unknown as T;
    },
    async requestWithPayload<T = JsonValue>(
      method: string,
      params: JsonValue,
      timeout_ms?: number,
    ) {
      calls.push({ method, params, timeout: timeout_ms });
      const outcome = responder(params);
      return {
        result: outcome.result as unknown as T,
        payload: outcome.payload,
      };
    },
    async requestBinary<T = JsonValue>() {
      return {} as unknown as T;
    },
    async requestWithPayloadBinary<T = JsonValue>() {
      return { result: {} as unknown as T, payload: null };
    },
    addOnOpen() {},
    setPushHandler() {},
  };
  return { transport, calls };
}

const BASE_ORIGIN = "http://weblet.cogx.localhost";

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

// Weblet 本地读取：与一般插件一致的 Response 风格，底层分块走内部 IPC 方法。
describe("createWebletLocalFetch", () => {
  // 覆盖：大文件分块读取并按总大小合并，目录与根路径落到 index.html
  test("分块读取合并文件并规整路径", async () => {
    const { transport, calls } = createFakeTransport((params) => {
      const record = params as Record<string, unknown> | null;
      const offset = typeof record?.["offset"] === "number" ? (record["offset"] as number) : 0;
      if (offset === 0) {
        return {
          result: {
            status: 200,
            size: 5,
            chunk_length: 3,
            eof: false,
            content_type: "application/wasm",
          },
          payload: new Uint8Array([1, 2, 3]).buffer,
        };
      }
      return {
        result: {
          status: 200,
          size: 5,
          chunk_length: 2,
          eof: true,
          content_type: "application/wasm",
        },
        payload: new Uint8Array([4, 5]).buffer,
      };
    });
    const localFetch = createWebletLocalFetch(transport, BASE_ORIGIN);
    const response = await localFetch(
      "http://weblet.cogx.localhost/assets/core.wasm",
      { url: "http://weblet.cogx.localhost/assets/core.wasm" },
      {},
      1500,
    );
    expect(response.status).toBe(200);
    expect(response.ok).toBe(true);
    expect(response.headers["content-type"]).toBe("application/wasm");
    expect(response.headers["content-length"]).toBe("5");
    expect(Array.from(new Uint8Array(await response.arrayBuffer()))).toEqual([1, 2, 3, 4, 5]);
    expect(calls[0]).toEqual({
      method: "internal.weblet_local_fetch",
      params: { path: "assets/core.wasm", offset: 0 },
      timeout: 1500,
    });
    expect(calls[1].method).toBe("internal.weblet_local_fetch");
    expect(calls[1].params).toEqual({ path: "assets/core.wasm", offset: 3 });
    expect(calls[1].timeout).toBeGreaterThan(0);
    expect(calls[1].timeout).toBeLessThanOrEqual(1500);

    const directory = await localFetch(
      "http://weblet.cogx.localhost/assets/",
      { url: "http://weblet.cogx.localhost/assets/" },
      {},
      0,
    );
    expect(directory.status).toBe(200);
    expect(calls[2].params).toEqual({ path: "assets/index.html", offset: 0 });
    const root = await localFetch(
      "http://weblet.cogx.localhost/",
      { url: "http://weblet.cogx.localhost/" },
      {},
      0,
    );
    expect(root.status).toBe(200);
    expect(calls[4].params).toEqual({ path: "index.html", offset: 0 });
  });

  // 覆盖：宿主返回 404 时保持空响应体与空头；跨源地址直接 404 不发请求
  test("缺失文件与跨源地址返回 404", async () => {
    const { transport, calls } = createFakeTransport(() => ({
      result: { status: 404, size: 0, chunk_length: 0, eof: true },
      payload: new ArrayBuffer(0),
    }));
    const localFetch = createWebletLocalFetch(transport, BASE_ORIGIN);
    const missing = await localFetch(
      "http://weblet.cogx.localhost/missing.js",
      { url: "http://weblet.cogx.localhost/missing.js" },
      {},
      100,
    );
    expect(missing.status).toBe(404);
    expect(missing.ok).toBe(false);
    expect(missing.headers).toEqual({});
    expect((await missing.arrayBuffer()).byteLength).toBe(0);

    const foreign = await localFetch(
      "https://example.com/secret.txt",
      { url: "https://example.com/secret.txt" },
      {},
      100,
    );
    expect(foreign.status).toBe(404);
    expect(calls).toHaveLength(1);
  });

  // 覆盖：百分比编码路径先解码再请求；非法编码抛 INVALID_ARGUMENT
  test("解码路径并拒绝非法编码", async () => {
    const { transport, calls } = createFakeTransport(() => ({
      result: { status: 200, size: 1, chunk_length: 1, eof: true, content_type: "text/plain" },
      payload: new Uint8Array([65]).buffer,
    }));
    const localFetch = createWebletLocalFetch(transport, BASE_ORIGIN);
    const response = await localFetch(
      "http://weblet.cogx.localhost/%E4%B8%AD%E6%96%87.txt",
      { url: "http://weblet.cogx.localhost/%E4%B8%AD%E6%96%87.txt" },
      {},
      100,
    );
    expect(response.status).toBe(200);
    expect(calls[0].params).toEqual({ path: "中文.txt", offset: 0 });
    await expectApiError(
      localFetch(
        "http://weblet.cogx.localhost/%E0%A4%A",
        { url: "http://weblet.cogx.localhost/%E0%A4%A" },
        {},
        100,
      ),
      "INVALID_ARGUMENT",
    );
  });
});
