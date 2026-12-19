// 统一二进制帧编解码：与 Rust `contract/frame.rs` 共用同一套字节布局。

// 帧版本与类型字节，必须与 Rust 端常量保持一致。
export const FRAME_VERSION = 1;
export const FRAME_KIND_REQUEST = 1;
export const FRAME_KIND_RESPONSE = 2;
export const FRAME_KIND_PUSH = 3;
// 固定前缀 6 字节；头上限 2 MiB，整条消息上限 34 MiB（容纳 32 MB 载荷与头部）。
export const FRAME_PREFIX_LEN = 6;
export const FRAME_HEADER_MAX_BYTES = 2 * 1024 * 1024;
export const FRAME_MESSAGE_MAX_BYTES = 34 * 1024 * 1024;

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });

/// 解码后的二进制帧：类型、UTF-8 JSON 头文本与原始二进制载荷。
export interface DecodedBinaryFrame {
  kind: number;
  headerText: string;
  payload: ArrayBuffer;
}

// 组装二进制帧：6 字节前缀 + UTF-8 JSON 头 + 原始载荷。
export function encodeBinaryFrame(
  kind: number,
  headerText: string,
  payload?: ArrayBuffer,
): ArrayBuffer {
  if (kind < FRAME_KIND_REQUEST || kind > FRAME_KIND_PUSH) {
    throw new RangeError("invalid frame kind");
  }
  const headerBytes = encoder.encode(headerText);
  if (headerBytes.length > FRAME_HEADER_MAX_BYTES) {
    throw new RangeError("frame header exceeds maximum size");
  }
  const payloadBytes = payload === undefined ? new Uint8Array(0) : new Uint8Array(payload);
  const total = FRAME_PREFIX_LEN + headerBytes.length + payloadBytes.length;
  if (total > FRAME_MESSAGE_MAX_BYTES) {
    throw new RangeError("frame exceeds maximum message size");
  }
  const buffer = new ArrayBuffer(total);
  const view = new DataView(buffer);
  view.setUint8(0, FRAME_VERSION);
  view.setUint8(1, kind);
  view.setUint32(2, headerBytes.length, false);
  const output = new Uint8Array(buffer);
  output.set(headerBytes, FRAME_PREFIX_LEN);
  output.set(payloadBytes, FRAME_PREFIX_LEN + headerBytes.length);
  return buffer;
}

// 解析二进制帧；版本、类型、头长度或截断任一非法都返回 null。
export function decodeBinaryFrame(buffer: ArrayBuffer): DecodedBinaryFrame | null {
  if (buffer.byteLength < FRAME_PREFIX_LEN) {
    return null;
  }
  const view = new DataView(buffer);
  if (view.getUint8(0) !== FRAME_VERSION) {
    return null;
  }
  const kind = view.getUint8(1);
  if (kind < FRAME_KIND_REQUEST || kind > FRAME_KIND_PUSH) {
    return null;
  }
  const headerLen = view.getUint32(2, false);
  if (headerLen > FRAME_HEADER_MAX_BYTES) {
    return null;
  }
  const headerEnd = FRAME_PREFIX_LEN + headerLen;
  if (headerEnd > buffer.byteLength) {
    return null;
  }
  let headerText: string;
  try {
    headerText = decoder.decode(new Uint8Array(buffer, FRAME_PREFIX_LEN, headerLen));
  } catch {
    return null;
  }
  const payload = buffer.slice(headerEnd);
  return { kind, headerText, payload };
}
