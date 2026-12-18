// 宿主前端 JSON 帧编解码：请求头编码与入站响应/推送结构校验。

import type { PushFrame } from "@shared/types/PushFrame";
import type { RequestFrame } from "@shared/types/RequestFrame";
import type { ResponseFrame } from "@shared/types/ResponseFrame";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 序列化请求帧；序列化失败由调用方归类为参数错误。
export function encodeHostRequest(frame: RequestFrame): string {
  return JSON.stringify(frame);
}

// 解析入站 JSON 头：推送与成功/失败响应按字段形状区分，非法结构返回 null。
export function decodeHostIncoming(raw: string): ResponseFrame | PushFrame | null {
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
