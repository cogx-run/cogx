// cogx.fetch 顶层函数：本地相对路径按运行环境走 HTTP 静态读取或 IPC 代读，跨域出网经宿主传输代发。

import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

export interface FetchOptions {
  url: string;
  method?: string;
  headers?: Record<string, string>;
  body?: string | ArrayBuffer;
  timeout?: number;
}

/// 统一的 Response 风格返回：本地相对读取与出网代发形状一致。
export interface FetchResponse {
  status: number;
  ok: boolean;
  headers: Record<string, string>;
  text(): Promise<string>;
  json(): Promise<unknown>;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/// `cogx.fetch` 入口类型：按 URL 自动分流本地静态读取与出网授权代发。
export type CogxFetch = (options: FetchOptions) => Promise<FetchResponse>;

/// fetch 目标落点：local 表示本插件域静态资源，remote 表示经宿主代发的出网请求。
export interface ResolvedFetchTarget {
  scope: "local" | "remote";
  href: string;
}

// 主机与默认值与 Rust 端 fetch 实现保持一致。
const DEFAULT_TIMEOUT_MS = 30000;
const RAW_FETCH_HEADER = "X-Cogx-Raw";
const FORBIDDEN_REQUEST_HEADERS = ["cookie", "origin", "referer", "host"];

interface WireFetchResult {
  status: number;
  headers?: Record<string, string>;
}

// 解析并校验 fetch 目标：只接受 http/https，按当前页面地址解析相对路径，区分本地与出网。
export function resolveFetchTarget(url: string, baseHref: string): ResolvedFetchTarget {
  if (typeof url !== "string" || url.trim().length === 0) {
    throw createApiError("INVALID_ARGUMENT", "fetch url must be a non-empty string", null);
  }
  let base: URL;
  try {
    base = new URL(baseHref);
  } catch {
    throw createApiError("INVALID_ARGUMENT", "invalid base url", null);
  }
  let resolved: URL;
  try {
    resolved = new URL(url, base);
  } catch {
    throw createApiError("INVALID_ARGUMENT", "invalid fetch url", null);
  }
  if (resolved.protocol !== "http:" && resolved.protocol !== "https:") {
    throw createApiError(
      "INVALID_ARGUMENT",
      `unsupported fetch scheme: ${resolved.protocol}`,
      null,
    );
  }
  return {
    scope: resolved.origin === base.origin ? "local" : "remote",
    href: resolved.toString(),
  };
}

// 校验 timeout：缺省 30 秒，0 表示无限时，负数或非数字按参数错误拒绝。
export function parseFetchTimeout(timeout: number | undefined): number {
  if (timeout === undefined) {
    return DEFAULT_TIMEOUT_MS;
  }
  if (typeof timeout !== "number" || !Number.isFinite(timeout) || timeout < 0) {
    throw createApiError("INVALID_ARGUMENT", "fetch timeout must be a non-negative number", null);
  }
  return timeout;
}

// 校验并规整请求头：拒绝浏览器标准禁止头，键名统一小写。
function normalizeRequestHeaders(
  headers: Record<string, string> | undefined,
): Record<string, string> {
  const result: Record<string, string> = {};
  if (headers === undefined) {
    return result;
  }
  for (const [name, value] of Object.entries(headers)) {
    const lower = name.trim().toLowerCase();
    if (FORBIDDEN_REQUEST_HEADERS.includes(lower)) {
      throw createApiError("INVALID_ARGUMENT", `forbidden fetch request header: ${lower}`, null);
    }
    if (typeof value !== "string") {
      throw createApiError("INVALID_ARGUMENT", `invalid fetch header value for ${name}`, null);
    }
    result[lower] = value;
  }
  return result;
}

/// 用状态、响应头与原始字节构造 Response 风格对象；Weblet 经 IPC 读取文件时复用。
export function createFetchResponse(
  status: number,
  headers: Record<string, string>,
  bytes: ArrayBuffer,
): FetchResponse {
  const decoder = new TextDecoder();
  const text = decoder.decode(bytes);
  return {
    status,
    ok: status >= 200 && status < 300,
    headers,
    async text(): Promise<string> {
      return decoder.decode(bytes);
    },
    async json(): Promise<unknown> {
      return JSON.parse(text) as unknown;
    },
    async arrayBuffer(): Promise<ArrayBuffer> {
      return bytes.slice(0);
    },
  };
}

/// 本地文件读取处理器：一般插件走浏览器 HTTP 静态服务，Weblet 走宿主 IPC 代读。
export type LocalFetchHandler = (
  href: string,
  options: FetchOptions,
  headers: Record<string, string>,
  timeoutMs: number,
) => Promise<FetchResponse>;

/// `cogx.fetch` 运行环境；baseHref 缺省取当前页面地址。
export interface FetchEnvironment {
  baseHref?: string;
  localFetch?: LocalFetchHandler;
}

// 本地读取默认实现：用浏览器 fetch 请求同源原始文件，带内部标记头跳过 HTML 注入。
async function browserLocalFetch(
  href: string,
  options: FetchOptions,
  headers: Record<string, string>,
  timeoutMs: number,
): Promise<FetchResponse> {
  const controller = new AbortController();
  let timedOut = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  if (timeoutMs > 0) {
    timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
    }, timeoutMs);
  }
  try {
    const requestHeaders: Record<string, string> = { ...headers, [RAW_FETCH_HEADER]: "1" };
    const response = await fetch(href, {
      method: options.method ?? "GET",
      headers: requestHeaders,
      body: options.body,
      signal: controller.signal,
    });
    const bytes = await response.arrayBuffer();
    const responseHeaders: Record<string, string> = {};
    // 本地 404 按约定返回空 headers，不暴露服务端诊断头。
    if (response.status !== 404) {
      response.headers.forEach((value, key) => {
        responseHeaders[key.toLowerCase()] = value;
      });
    }
    return createFetchResponse(response.status, responseHeaders, bytes);
  } catch {
    if (timedOut) {
      throw createApiError("TIMEOUT", "fetch request timed out", null);
    }
    throw createApiError("NETWORK_ERROR", "local fetch request failed", null);
  } finally {
    if (timer !== null) {
      clearTimeout(timer);
    }
  }
}

// 出网请求：经宿主 WS 的 fetch 方法代发，响应体通过二进制载荷返回。
async function fetchRemote(
  transport: PluginTransport,
  href: string,
  options: FetchOptions,
  headers: Record<string, string>,
  timeoutMs: number,
): Promise<FetchResponse> {
  const params: Record<string, JsonValue> = { url: href, timeout: timeoutMs };
  if (options.method !== undefined) {
    params["method"] = options.method;
  }
  if (Object.keys(headers).length > 0) {
    params["headers"] = headers;
  }
  let outcome: { result: WireFetchResult; payload: ArrayBuffer | null };
  if (options.body instanceof ArrayBuffer) {
    params["body_type"] = "binary";
    outcome = await transport.requestWithPayloadBinary<WireFetchResult>(
      "fetch",
      params,
      options.body,
      timeoutMs,
    );
  } else {
    if (typeof options.body === "string") {
      params["body"] = options.body;
    }
    outcome = await transport.requestWithPayload<WireFetchResult>("fetch", params, timeoutMs);
  }
  const responseHeaders: Record<string, string> = {};
  const wireHeaders = outcome.result.headers ?? {};
  for (const [name, value] of Object.entries(wireHeaders)) {
    responseHeaders[name.toLowerCase()] = value;
  }
  const bytes = outcome.payload ?? new ArrayBuffer(0);
  return createFetchResponse(outcome.result.status, responseHeaders, bytes);
}

/// 创建 `cogx.fetch`：baseHref 与本地读取实现由运行环境注入，默认使用浏览器同源 HTTP。
export function createFetch(
  transport: PluginTransport,
  environment: FetchEnvironment = {},
): CogxFetch {
  const browserFetch: LocalFetchHandler = (href, options, headers, timeoutMs) =>
    browserLocalFetch(href, options, headers, timeoutMs);
  return async (options: FetchOptions): Promise<FetchResponse> => {
    const base = environment.baseHref ?? window.location.href;
    const target = resolveFetchTarget(options.url, base);
    const timeoutMs = parseFetchTimeout(options.timeout);
    const headers = normalizeRequestHeaders(options.headers);
    if (target.scope === "local") {
      const localFetch = environment.localFetch ?? browserFetch;
      return localFetch(target.href, options, headers, timeoutMs);
    }
    return fetchRemote(transport, target.href, options, headers, timeoutMs);
  };
}
