// Weblet 页面运行时辅助：初始化引导数据读取与本地相对路径 fetch 代读。
// 页面内容与样式统一走注入通道，由 Rust 解析 index.html 后推送。

import { createApiError } from "@src/api/error";
import { createFetchResponse } from "@src/api/fetch";
import type { FetchResponse } from "@src/api/fetch";
import type { LocalFetchHandler } from "@src/api/fetch";
import { INTERNAL_INJECT_EVENT } from "@src/internal";
import type { PluginTransport } from "@src/transport/types";

/// Weblet 相对路径 fetch 的虚拟根地址：只用于拼出同源本地路径，不发起真实 HTTP。
export const WEBLET_BASE_HREF = "http://weblet.cogx.localhost/index.html";

interface LocalFetchResult {
  status: number;
  size: number;
  chunk_length: number;
  eof: boolean;
  content_type?: string | null;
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

/// 解析 `_cogx_inject` 帧里的 `document-css` 样式：主题切换时更新页面里的 `<style data-cogx-base>`。
export function createWebletBaseCssReceiver(): (frame: { event: string; data: unknown }) => void {
  return (frame) => {
    if (frame.event !== INTERNAL_INJECT_EVENT) {
      return;
    }
    const data = frame.data;
    if (typeof data !== "object" || data === null) {
      return;
    }
    const record = data as Record<string, unknown>;
    if (record["target"] !== "document-css") {
      return;
    }
    const css = record["css"];
    if (typeof css !== "string") {
      return;
    }
    let style = document.head.querySelector<HTMLStyleElement>("style[data-cogx-base]");
    if (style === null) {
      style = document.createElement("style");
      style.setAttribute("data-cogx-base", "");
      document.head.appendChild(style);
    }
    style.textContent = css;
  };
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
      throw createApiError("INVALID_ARGUMENT", "invalid local fetch url");
    }
    if (target.origin !== baseOrigin) {
      return createFetchResponse(404, {}, new ArrayBuffer(0));
    }
    let decodedPath: string;
    try {
      decodedPath = decodeURIComponent(target.pathname);
    } catch {
      throw createApiError("INVALID_ARGUMENT", "invalid local fetch path");
    }
    let relative = decodedPath.replace(/^\/+/, "");
    if (relative === "" || relative.endsWith("/")) {
      relative = `${relative}index.html`;
    }
    const chunks: Uint8Array[] = [];
    let offset = 0;
    let totalSize = 0;
    let contentType = "application/octet-stream";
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
      if (typeof outcome.result.content_type === "string" && outcome.result.content_type !== "") {
        contentType = outcome.result.content_type;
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
      "content-type": contentType,
      "content-length": String(merged.byteLength),
    };
    return createFetchResponse(200, headers, merged.buffer);
  };
}
