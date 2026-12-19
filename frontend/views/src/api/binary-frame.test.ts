// 宿主前端二进制帧编解码单元测试。

import { describe, expect, test } from "bun:test";
import {
  FRAME_HEADER_MAX_BYTES,
  FRAME_KIND_REQUEST,
  FRAME_KIND_RESPONSE,
  decodeBinaryFrame,
  encodeBinaryFrame,
} from "@shared/protocol/frame";

// 二进制帧编解码：往返、无载荷与非法输入。
describe("宿主二进制帧编解码", () => {
  // 覆盖：带载荷请求帧编码后能原样解析。
  test("请求帧头与载荷往返", () => {
    const payload = new Uint8Array([0, 1, 2, 255]).buffer;
    const frame = encodeBinaryFrame(FRAME_KIND_REQUEST, '{"id":1}', payload);
    const decoded = decodeBinaryFrame(frame);
    expect(decoded).not.toBeNull();
    if (decoded === null) {
      return;
    }
    expect(decoded.kind).toBe(FRAME_KIND_REQUEST);
    expect(decoded.headerText).toBe('{"id":1}');
    expect(Array.from(new Uint8Array(decoded.payload))).toEqual([0, 1, 2, 255]);
  });

  // 覆盖：无载荷响应帧载荷为空，中文 JSON 头按 UTF-8 往返。
  test("无载荷与中文头往返", () => {
    const header = JSON.stringify({ text: "工作区" });
    const decoded = decodeBinaryFrame(encodeBinaryFrame(FRAME_KIND_RESPONSE, header));
    expect(decoded?.payload.byteLength).toBe(0);
    expect(decoded?.headerText).toBe(header);
  });

  // 覆盖：截断、错版本、错类型与超长头解码返回 null。
  test("拒绝非法帧", () => {
    expect(decodeBinaryFrame(new ArrayBuffer(5))).toBeNull();
    const badVersion = new Uint8Array(encodeBinaryFrame(FRAME_KIND_REQUEST, "{}"));
    badVersion[0] = 9;
    expect(decodeBinaryFrame(badVersion.buffer)).toBeNull();

    const badKind = new Uint8Array(encodeBinaryFrame(FRAME_KIND_REQUEST, "{}"));
    badKind[1] = 9;
    expect(decodeBinaryFrame(badKind.buffer)).toBeNull();

    const headerTooLong = new Uint8Array(6);
    const view = new DataView(headerTooLong.buffer);
    view.setUint8(0, 1);
    view.setUint8(1, 2);
    view.setUint32(2, FRAME_HEADER_MAX_BYTES + 1, false);
    expect(decodeBinaryFrame(headerTooLong.buffer)).toBeNull();
  });

  // 覆盖：编码时拒绝非法类型与超长头。
  test("编码拒绝非法输入", () => {
    expect(() => encodeBinaryFrame(9, "{}")).toThrow();
    expect(() =>
      encodeBinaryFrame(FRAME_KIND_REQUEST, "x".repeat(FRAME_HEADER_MAX_BYTES + 1)),
    ).toThrow();
  });
});
