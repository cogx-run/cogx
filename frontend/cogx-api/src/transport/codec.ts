// JSON 头编解码层：只负责帧对象与 JSON 文本互转，不关心二进制信封、连接与回调。

import type { PushFrame } from "@shared/types/PushFrame";
import type { RequestFrame } from "@shared/types/RequestFrame";
import type { ResponseFrame } from "@shared/types/ResponseFrame";

export type IncomingFrame = ResponseFrame | PushFrame;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 序列化请求帧；序列化失败由调用方按参数错误处理，不混入通信错误。
export function encodeRequestFrame(frame: RequestFrame): string {
  return JSON.stringify(frame);
}

// 解析入站文本帧并做最小结构校验；非法或不符合契约的帧返回 null。
export function decodeIncomingFrame(raw: string): IncomingFrame | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!isRecord(parsed)) {
    return null;
  }
  if (typeof parsed["event"] === "string" && !("id" in parsed)) {
    const sender = parsed["sender"];
    const senderOk = sender === null || typeof sender === "string";
    if (!senderOk || !("data" in parsed)) {
      return null;
    }
    return parsed as unknown as PushFrame;
  }
  if (typeof parsed["id"] === "number" && typeof parsed["ok"] === "boolean") {
    if (parsed["ok"] === true && "result" in parsed) {
      return parsed as unknown as ResponseFrame;
    }
    if (parsed["ok"] === false && isRecord(parsed["error"])) {
      const error = parsed["error"];
      if (typeof error["code"] === "string" && typeof error["message"] === "string") {
        return parsed as unknown as ResponseFrame;
      }
    }
  }
  return null;
}
