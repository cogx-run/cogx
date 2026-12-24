// Weblet 页面运行时辅助：初始化引导数据读取与本地相对路径 fetch 代读。
// 页面内容与样式统一走注入通道，由 Rust 解析 index.html 后推送。

import { createApiError } from "@src/api/error";
import { createFetchResponse } from "@src/api/fetch";
import type { FetchResponse } from "@src/api/fetch";
import type { LocalFetchHandler } from "@src/api/fetch";
import type { PluginTransport } from "@src/transport/types";

/// Weblet 相对路径 fetch 的虚拟根地址：只用于拼出同源本地路径，不发起真实 HTTP。
export const WEBLET_BASE_HREF = "http://weblet.cogx.localhost/index.html";

interface LocalFetchResult {
  status: number;
  size: number;
  chunk_length: number;
  eof: boolean;
}

// 从初始化脚本临时挂载的全局读取引导数据文本并立即删除，避免页面脚本看到。
export function readWebletBootstrapText(): string | null {
  const host = window as unknown as { __COGX_IPC_BOOTSTRAP__?: unknown };
  const value = host.__COGX_IPC_BOOTSTRAP__;
  try {
    delete host.__COGX_IPC_BOOTSTRAP__;
  } catch {
    // 属性不可删除时忽略，包装脚本的 finally 会再次清理。
  }
  return typeof value === "string" ? value : null;
}

// 按扩展名推测本地文件 MIME 类型，保证与普通静态资源返回一致的 content-type。
function guessMediaType(path: string): string {
  const lower = path.toLowerCase();
  const extension = lower.slice(lower.lastIndexOf(".") + 1);
  switch (extension) {
    case "html":
    case "htm":
      return "text/html; charset=utf-8";
    case "css":
      return "text/css; charset=utf-8";
    case "js":
    case "mjs":
      return "text/javascript; charset=utf-8";
    case "json":
      return "application/json; charset=utf-8";
    case "svg":
      return "image/svg+xml";
    case "png":
      return "image/png";
    case "jpg":
    case "jpeg":
      return "image/jpeg";
    case "gif":
      return "image/gif";
    case "webp":
      return "image/webp";
    case "ico":
      return "image/x-icon";
    case "wasm":
      return "application/wasm";
    case "txt":
    case "md":
      return "text/plain; charset=utf-8";
    default:
      return "application/octet-stream";
  }
}

// Weblet 本地相对路径读取：经 IPC 分块代读插件目录文件，返回与一般插件一致的 Response。
export function createWebletLocalFetch(
  transport: PluginTransport,
  baseOrigin: string,
): LocalFetchHandler {
  return async (href: string, _options, _headers, timeoutMs: number): Promise<FetchResponse> => {
    let target: URL;
    try {
      target = new URL(href);
    } catch {
      throw createApiError("INVALID_ARGUMENT", "invalid local fetch url", null);
    }
    if (target.origin !== baseOrigin) {
      return createFetchResponse(404, {}, new ArrayBuffer(0));
    }
    let decodedPath: string;
    try {
      decodedPath = decodeURIComponent(target.pathname);
    } catch {
      throw createApiError("INVALID_ARGUMENT", "invalid local fetch path", null);
    }
    let relative = decodedPath.replace(/^\/+/, "");
    if (relative === "" || relative.endsWith("/")) {
      relative = `${relative}index.html`;
    }
    const chunks: Uint8Array[] = [];
    let offset = 0;
    let totalSize = 0;
    const deadline = timeoutMs > 0 ? Date.now() + timeoutMs : null;
    while (true) {
      let remaining = timeoutMs;
      if (deadline !== null) {
        remaining = deadline - Date.now();
        if (remaining <= 0) {
          throw createApiError("TIMEOUT", "local fetch timed out");
        }
      }
      const outcome = await transport.requestWithPayload<LocalFetchResult>(
        "internal.weblet_local_fetch",
        { path: relative, offset },
        remaining,
      );
      const status = outcome.result.status;
      if (status !== 200) {
        return createFetchResponse(status, {}, new ArrayBuffer(0));
      }
      totalSize = outcome.result.size;
      const payload = outcome.payload ?? new ArrayBuffer(0);
      chunks.push(new Uint8Array(payload));
      offset += outcome.result.chunk_length;
      if (outcome.result.eof || outcome.result.chunk_length <= 0) {
        break;
      }
    }
    const merged = new Uint8Array(totalSize > 0 ? totalSize : offset);
    let cursor = 0;
    for (const chunk of chunks) {
      merged.set(chunk, cursor);
      cursor += chunk.length;
    }
    const headers: Record<string, string> = {
      "content-type": guessMediaType(relative),
      "content-length": String(merged.byteLength),
    };
    return createFetchResponse(200, headers, merged.buffer);
  };
}
