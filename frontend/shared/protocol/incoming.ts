// 入站二进制帧统一解码：把原始字节拆成“推送帧”或“响应帧”两类结果，供所有传输层复用。

import type { PushFrame } from "../types/PushFrame";
import type { ResponseFrame } from "../types/ResponseFrame";
import { decodeIncomingFrame } from "./codec";
import { decodeBinaryFrame } from "./frame";

/// 入站推送帧：binary 为真时 payload 为原始二进制载荷，否则为 null。
export interface IncomingPush {
  /// 固定为 push。
  kind: "push";
  /// 推送帧头。
  frame: PushFrame;
  /// binary 为真时为原始载荷，否则为 null。
  payload: ArrayBuffer | null;
}

/// 入站响应帧：payload 为响应附带的原始载荷。
export interface IncomingResponse {
  /// 固定为 response。
  kind: "response";
  /// 响应帧头。
  frame: ResponseFrame;
  /// 响应附带的原始二进制载荷。
  payload: ArrayBuffer;
}

export type IncomingMessage = IncomingPush | IncomingResponse;

/// 解码一条二进制入站消息；格式错误或头结构异常时返回 null。
export function decodeIncomingMessage(bytes: ArrayBuffer): IncomingMessage | null {
  const decoded = decodeBinaryFrame(bytes);
  if (decoded === null) {
    return null;
  }
  const frame = decodeIncomingFrame(decoded.headerText);
  if (frame === null) {
    return null;
  }
  if ("event" in frame) {
    return {
      kind: "push",
      frame,
      payload: frame.binary ? decoded.payload : null,
    };
  }
  return {
    kind: "response",
    frame,
    payload: decoded.payload,
  };
}
