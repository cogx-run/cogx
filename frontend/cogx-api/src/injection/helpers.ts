// 注入管理器纯工具：类型守卫、编码转换、脚本包装与占位符替换。

import { ASSET_PLACEHOLDER_PATTERN } from "@src/injection/types";
import type { InjectRole, ScriptOutcome } from "@src/injection/types";

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isRole(value: unknown): value is InjectRole {
  return value === "template" || value === "style" || value === "script" || value === "asset";
}

export function isThenable(value: unknown): value is PromiseLike<unknown> {
  if (typeof value !== "object" && typeof value !== "function") {
    return false;
  }
  if (value === null) {
    return false;
  }
  return typeof (value as { then?: unknown }).then === "function";
}

// 解码 UTF-8 文本；Style、模板与脚本的字节统一按 UTF-8 读取。
export function decodeText(bytes: Uint8Array): string {
  return new TextDecoder().decode(bytes);
}

// 复制成独立 ArrayBuffer，避免 Blob 持有外部可变视图。
export function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer as ArrayBuffer;
}

/// 把临时 holder 与源码包装成宿主脚本：调用后把返回值或异常回报给注入管理器。
export function buildHostScriptWrapper(holderKey: string, source: string): string {
  const key = JSON.stringify(holderKey);
  return `(function(){var h=globalThis[${key}];if(!h){return;}try{var r=(function(ctx){${source}\n})(h.ctx);h.done(r,null);}catch(e){h.done(null,e);}})();`;
}

// 等待 Promise 或超时；超时返回 null，由调用方记录警告并继续。
export function waitOutcome(
  promise: Promise<ScriptOutcome>,
  timeoutMs: number,
): Promise<ScriptOutcome | null> {
  if (timeoutMs <= 0) {
    return promise;
  }
  return new Promise<ScriptOutcome | null>((resolve) => {
    let settled = false;
    const timer = setTimeout(() => {
      if (settled) {
        return;
      }
      settled = true;
      resolve(null);
    }, timeoutMs);
    promise.then((value) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(timer);
      resolve(value);
    });
  });
}

// 把 CSS 文本与模板里的 `cogx-asset://<path>` 占位替换为 Blob URL。
export function replacePlaceholders(text: string, assets: Record<string, string>): string {
  return text.replace(ASSET_PLACEHOLDER_PATTERN, (match: string, rawPath: string) => {
    const url = assets[rawPath];
    if (url === undefined) {
      return match;
    }
    return url;
  });
}
