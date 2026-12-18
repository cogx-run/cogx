// 二进制帧编解码单元测试：覆盖往返、跨端黄金字节、边界拒绝与编码校验。

import { describe, expect, test } from "bun:test";

import {
  FRAME_HEADER_MAX_BYTES,
  FRAME_KIND_PUSH,
  FRAME_KIND_REQUEST,
  FRAME_KIND_RESPONSE,
  decodeBinaryFrame,
  encodeBinaryFrame,
} from "@src/transport/binary-frame";

// 编解码器主流程：正常往返、固定字节样例与非法输入拦截。
describe("二进制帧编解码", () => {
  // 覆盖：请求头与二进制载荷原样往返
  test("请求头与二进制载荷原样往返", () => {
    const payload = new Uint8Array([0, 1, 2, 255, 128]).buffer;
    const frame = encodeBinaryFrame(
      FRAME_KIND_REQUEST,
      '{"id":1,"method":"storage.write"}',
      payload,
    );
    const decoded = decodeBinaryFrame(frame);
    expect(decoded).not.toBeNull();
    if (decoded === null) {
      return;
    }
    expect(decoded.kind).toBe(FRAME_KIND_REQUEST);
    expect(decoded.headerText).toBe('{"id":1,"method":"storage.write"}');
    expect(Array.from(new Uint8Array(decoded.payload))).toEqual([0, 1, 2, 255, 128]);
  });

  // 覆盖：固定字节样例与 Rust 端保持完全一致
  test("固定字节样例与 Rust 端保持完全一致", () => {
    const expected = new Uint8Array([1, 2, 0, 0, 0, 8, 123, 34, 105, 100, 34, 58, 49, 125, 0, 255]);
    const frame = encodeBinaryFrame(
      FRAME_KIND_RESPONSE,
      '{"id":1}',
      new Uint8Array([0, 255]).buffer,
    );
    expect(Array.from(new Uint8Array(frame))).toEqual(Array.from(expected));
    const decoded = decodeBinaryFrame(expected.buffer);
    expect(decoded).not.toBeNull();
    if (decoded !== null) {
      expect(decoded.kind).toBe(FRAME_KIND_RESPONSE);
      expect(decoded.headerText).toBe('{"id":1}');
      expect(Array.from(new Uint8Array(decoded.payload))).toEqual([0, 255]);
    }
  });

  // 覆盖：无载荷响应帧载荷长度为 0
  test("无载荷响应帧载荷长度为 0", () => {
    const frame = encodeBinaryFrame(FRAME_KIND_RESPONSE, '{"id":2,"ok":true,"result":{}}');
    const decoded = decodeBinaryFrame(frame);
    expect(decoded).not.toBeNull();
    if (decoded !== null) {
      expect(decoded.payload.byteLength).toBe(0);
      expect(decoded.kind).toBe(FRAME_KIND_RESPONSE);
    }
  });

  // 覆盖：中文 JSON 头按 UTF-8 往返
  test("中文 JSON 头按 UTF-8 往返", () => {
    const header = JSON.stringify({ text: "存储配额已满" });
    const frame = encodeBinaryFrame(FRAME_KIND_PUSH, header);
    const decoded = decodeBinaryFrame(frame);
    expect(decoded?.headerText).toBe(header);
  });

  // 覆盖：拒绝截断、错版本、错类型与超长头
  test("拒绝截断、错版本、错类型与超长头", () => {
    expect(decodeBinaryFrame(new ArrayBuffer(5))).toBeNull();
    const frame = encodeBinaryFrame(FRAME_KIND_REQUEST, "{}");
    const bytes = new Uint8Array(frame);
    bytes[0] = 9;
    expect(decodeBinaryFrame(frame)).toBeNull();

    const wrongKind = new Uint8Array(encodeBinaryFrame(FRAME_KIND_REQUEST, "{}"));
    wrongKind[1] = 9;
    expect(decodeBinaryFrame(wrongKind.buffer)).toBeNull();

    const truncated = encodeBinaryFrame(FRAME_KIND_REQUEST, '{"a":1}');
    expect(decodeBinaryFrame(truncated.slice(0, 8))).toBeNull();

    const headerTooLong = new Uint8Array(6);
    const view = new DataView(headerTooLong.buffer);
    view.setUint8(0, 1);
    view.setUint8(1, 2);
    view.setUint32(2, FRAME_HEADER_MAX_BYTES + 1, false);
    expect(decodeBinaryFrame(headerTooLong.buffer)).toBeNull();
  });

  // 覆盖：非法类型或超长头拒绝编码
  test("非法类型或超长头拒绝编码", () => {
    expect(() => encodeBinaryFrame(9, "{}")).toThrow();
    expect(() =>
      encodeBinaryFrame(FRAME_KIND_REQUEST, "x".repeat(FRAME_HEADER_MAX_BYTES + 1)),
    ).toThrow();
  });
});
