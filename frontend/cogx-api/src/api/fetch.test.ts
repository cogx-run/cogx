// cogx.fetch 单元测试：覆盖目标解析、超时校验、本地原始读取与出网参数/响应转换。

import { describe, expect, test } from "bun:test";

import type { CogxApiError } from "@src/api/error";
import { createApiError } from "@src/api/error";
import { createFetch, parseFetchTimeout, resolveFetchTarget } from "@src/api/fetch";
import type { PluginTransport } from "@src/transport/types";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";

const PAGE_URL = "http://demo.local.w-00.localhost:43120/app/index.html";

interface RecordedFetchCall {
  kind: "withPayload" | "withPayloadBinary";
  method: string;
  params: JsonValue;
  payload?: ArrayBuffer;
  timeoutMs?: number;
}

// 构造只关注 fetch 调用的假传输层。
function createFakeTransport(responder: () => { result: JsonValue; payload: ArrayBuffer | null }): {
  transport: PluginTransport;
  calls: RecordedFetchCall[];
} {
  const calls: RecordedFetchCall[] = [];
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(): Promise<T> {
      return {} as T;
    },
    async requestWithPayload<T = JsonValue>(
      method: string,
      params: JsonValue,
      timeoutMs?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      calls.push({ kind: "withPayload", method, params, timeoutMs });
      const response = responder();
      return { result: response.result as T, payload: response.payload };
    },
    async requestBinary<T = JsonValue>(): Promise<T> {
      return {} as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(
      method: string,
      params: JsonValue,
      payload: ArrayBuffer,
      timeoutMs?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      calls.push({ kind: "withPayloadBinary", method, params, payload, timeoutMs });
      const response = responder();
      return { result: response.result as T, payload: response.payload };
    },
    addOnOpen() {},
    setPushHandler() {},
  };
  return { transport, calls };
}

// 覆盖：相对路径解析、本地/出网区分与非法协议拒绝。
describe("resolveFetchTarget", () => {
  // 覆盖：相对路径解析为本地插件域读取，跨域解析为出网请求。
  test("相对路径落在当前插件域为本地读取，跨域为出网", () => {
    expect(resolveFetchTarget("./data.json", PAGE_URL)).toEqual({
      scope: "local",
      href: "http://demo.local.w-00.localhost:43120/app/data.json",
    });
    expect(resolveFetchTarget("/templates/a.html", PAGE_URL)).toEqual({
      scope: "local",
      href: "http://demo.local.w-00.localhost:43120/templates/a.html",
    });
    expect(resolveFetchTarget("https://api.example.com/v1/items?x=1", PAGE_URL)).toEqual({
      scope: "remote",
      href: "https://api.example.com/v1/items?x=1",
    });
  });

  // 覆盖：非 http/https、空串与非法地址都按参数错误拒绝。
  test("非 http/https、空串与非法地址抛 INVALID_ARGUMENT", () => {
    for (const bad of ["", "   ", "ftp://example.com/a", "file:///etc/passwd", "http://[bad"]) {
      let code = "";
      try {
        resolveFetchTarget(bad, PAGE_URL);
      } catch (error) {
        code = (error as CogxApiError).code;
      }
      expect(code).toBe("INVALID_ARGUMENT");
    }
  });
});

// 覆盖：timeout 缺省 30000，0 保留，负数/NaN 拒绝。
describe("parseFetchTimeout", () => {
  // 覆盖：超时参数的缺省值、零值与非法值回退规则。
  test("缺省、零与非法值", () => {
    expect(parseFetchTimeout(undefined)).toBe(30000);
    expect(parseFetchTimeout(0)).toBe(0);
    expect(parseFetchTimeout(500)).toBe(500);
    expect(() => parseFetchTimeout(-1)).toThrow();
    expect(() => parseFetchTimeout(Number.NaN)).toThrow();
  });
});

// 覆盖：出网 fetch 通过 WS 代发，参数 snake_case，响应构造 Response 风格对象。
describe("createFetch 出网请求", () => {
  // 覆盖：文本请求体与文本响应体的封包解包。
  test("文本请求与响应转换", async () => {
    const bodyText = JSON.stringify({ ok: true });
    const { transport, calls } = createFakeTransport(() => ({
      result: { status: 201, headers: { "content-type": "application/json", "x-test": "1" } },
      payload: new TextEncoder().encode(bodyText).buffer,
    }));
    const fetchFn = createFetch(transport, { baseHref: PAGE_URL });
    const response = await fetchFn({
      url: "https://api.example.com/items",
      method: "POST",
      headers: { "X-Token": "abc" },
      body: "request-body",
      timeout: 1200,
    });
    expect(calls.length).toBe(1);
    expect(calls[0]?.kind).toBe("withPayload");
    expect(calls[0]?.method).toBe("fetch");
    expect(calls[0]?.params).toEqual({
      url: "https://api.example.com/items",
      method: "POST",
      headers: { "x-token": "abc" },
      body: "request-body",
      timeout: 1200,
    });
    expect(calls[0]?.timeoutMs).toBe(1200);
    expect(response.status).toBe(201);
    expect(response.ok).toBe(true);
    expect(response.headers).toEqual({
      "content-type": "application/json",
      "x-test": "1",
    });
    expect(await response.text()).toBe(bodyText);
    expect(await response.json()).toEqual({ ok: true });
    expect((await response.arrayBuffer()).byteLength).toBe(bodyText.length);
  });

  // 覆盖：出网二进制请求体走原始载荷，不转成 JSON 文本。
  test("二进制请求体走 requestWithPayloadBinary", async () => {
    const { transport, calls } = createFakeTransport(() => ({
      result: { status: 204, headers: {} },
      payload: null,
    }));
    const fetchFn = createFetch(transport, { baseHref: PAGE_URL });
    const payload = new Uint8Array([1, 2, 3]).buffer;
    const response = await fetchFn({
      url: "https://api.example.com/up",
      method: "PUT",
      body: payload,
    });
    expect(calls[0]?.kind).toBe("withPayloadBinary");
    expect(calls[0]?.params).toEqual({
      url: "https://api.example.com/up",
      method: "PUT",
      timeout: 30000,
      body_type: "binary",
    });
    expect(calls[0]?.payload).toBe(payload);
    expect(response.status).toBe(204);
    expect(response.ok).toBe(true);
    expect((await response.arrayBuffer()).byteLength).toBe(0);
  });

  // 覆盖：浏览器禁止的请求头在发出请求前被拒绝。
  test("禁止请求头在发请求前被拒", async () => {
    const { transport, calls } = createFakeTransport(() => ({
      result: { status: 200, headers: {} },
      payload: null,
    }));
    const fetchFn = createFetch(transport, { baseHref: PAGE_URL });
    let code = "";
    try {
      await fetchFn({
        url: "https://api.example.com/items",
        headers: { Cookie: "a=b" },
      });
    } catch (error) {
      code = (error as CogxApiError).code;
    }
    expect(code).toBe("INVALID_ARGUMENT");
    expect(calls.length).toBe(0);
  });

  // 覆盖：宿主错误结构原样转换为结构化异常，保留 actionUrl。
  test("宿主返回的 PERMISSION_DENIED 原样透传", async () => {
    const transport: PluginTransport = {
      start() {},
      dispose() {},
      async request<T = JsonValue>(): Promise<T> {
        return {} as T;
      },
      async requestWithPayload<T = JsonValue>(): Promise<{
        result: T;
        payload: ArrayBuffer | null;
      }> {
        throw createApiError(
          "PERMISSION_DENIED",
          "network host is not authorized",
          "cogx://settings/open?panel=permissions",
        );
      },
      async requestBinary<T = JsonValue>(): Promise<T> {
        return {} as T;
      },
      async requestWithPayloadBinary<T = JsonValue>(): Promise<{
        result: T;
        payload: ArrayBuffer | null;
      }> {
        return { result: {} as T, payload: null };
      },
      addOnOpen() {},
      setPushHandler() {},
    };
    const fetchFn = createFetch(transport, { baseHref: PAGE_URL });
    let caught: unknown = null;
    try {
      await fetchFn({ url: "https://api.example.com/items" });
    } catch (error) {
      caught = error;
    }
    expect((caught as CogxApiError).code).toBe("PERMISSION_DENIED");
    expect((caught as CogxApiError).actionUrl).toBe("cogx://settings/open?panel=permissions");
  });
});

// 覆盖：本地读取带原始标记头、返回原始内容；404 返回空 headers 且不抛异常。
describe("createFetch 本地读取", () => {
  // 覆盖：本地资源请求命中同源路径并附加原始响应头。
  test("相对路径请求同源资源并附加 X-Cogx-Raw", async () => {
    const originalFetch = globalThis.fetch;
    const recorded: Array<{ url: string; headers: Record<string, string>; method: string }> = [];
    globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const headers: Record<string, string> = {};
      if (init?.headers !== undefined && !(init.headers instanceof Headers)) {
        for (const [key, value] of Object.entries(init.headers as Record<string, string>)) {
          headers[key.toLowerCase()] = String(value);
        }
      }
      recorded.push({
        url: String(input),
        headers,
        method: init?.method ?? "GET",
      });
      return new Response("<div>raw</div>", {
        status: 200,
        headers: { "content-type": "text/html; charset=utf-8" },
      });
    }) as typeof fetch;
    try {
      const { transport } = createFakeTransport(() => ({
        result: { status: 200, headers: {} },
        payload: null,
      }));
      const fetchFn = createFetch(transport, { baseHref: PAGE_URL });
      const response = await fetchFn({ url: "./view.html" });
      expect(response.status).toBe(200);
      expect(response.ok).toBe(true);
      expect(response.headers["content-type"]).toBe("text/html; charset=utf-8");
      expect(await response.text()).toBe("<div>raw</div>");
      expect(recorded.length).toBe(1);
      expect(recorded[0]?.url).toBe("http://demo.local.w-00.localhost:43120/app/view.html");
      expect(recorded[0]?.headers["x-cogx-raw"]).toBe("1");
      expect(recorded[0]?.method).toBe("GET");
    } finally {
      globalThis.fetch = originalFetch;
    }
  });

  // 覆盖：本地读取 404 时返回空响应头与 ok:false，不抛异常。
  test("本地 404 返回空 headers 与 ok:false", async () => {
    const originalFetch = globalThis.fetch;
    globalThis.fetch = (async () =>
      new Response("not found", {
        status: 404,
        headers: { "content-type": "text/plain" },
      })) as unknown as typeof fetch;
    try {
      const { transport } = createFakeTransport(() => ({
        result: { status: 200, headers: {} },
        payload: null,
      }));
      const fetchFn = createFetch(transport, { baseHref: PAGE_URL });
      const response = await fetchFn({ url: "/missing.txt" });
      expect(response.status).toBe(404);
      expect(response.ok).toBe(false);
      expect(response.headers).toEqual({});
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
