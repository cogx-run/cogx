import { describe, expect, test } from "bun:test";
import type { RequestFrame } from "@shared/types/RequestFrame";
import { decodeIncomingFrame } from "@src/transport/codec";
import { encodeRequestFrame } from "@src/transport/codec";

describe("encodeRequestFrame", () => {
  test("输出固定信封字段", () => {
    const frame: RequestFrame = {
      id: 7,
      token: "0123456789abcdef0123456789abcdef",
      method: "events.on",
      params: { id: 1, events: ["ping"] },
    };
    expect(JSON.parse(encodeRequestFrame(frame))).toEqual({
      id: 7,
      token: "0123456789abcdef0123456789abcdef",
      method: "events.on",
      params: { id: 1, events: ["ping"] },
    });
  });

  test("不可序列化参数时抛出异常，交由调用方处理", () => {
    const frame = {
      id: 1,
      token: "t",
      method: "events.emit",
      params: { data: BigInt(1) },
    } as unknown as RequestFrame;
    expect(() => encodeRequestFrame(frame)).toThrow();
  });
});

describe("decodeIncomingFrame", () => {
  test("解析成功响应与空 result", () => {
    const frame = decodeIncomingFrame(
      JSON.stringify({ id: 1, ok: true, result: { content: "1" } }),
    );
    expect(frame).toEqual({ id: 1, ok: true, result: { content: "1" } });

    const nullResult = decodeIncomingFrame(JSON.stringify({ id: 2, ok: true, result: null }));
    expect(nullResult).not.toBeNull();
    expect(nullResult && "result" in nullResult ? nullResult.result : "bad").toBeNull();
  });

  test("解析插件错误与宿主错误", () => {
    const pluginError = decodeIncomingFrame(
      JSON.stringify({
        id: 3,
        ok: false,
        error: { code: "NOT_FOUND", message: "missing", action_url: null },
      }),
    );
    expect(pluginError).not.toBeNull();

    const hostError = decodeIncomingFrame(
      JSON.stringify({ id: 4, ok: false, error: { code: "INTERNAL", message: "boom" } }),
    );
    expect(hostError).not.toBeNull();
  });

  test("解析推送帧并接受 null sender", () => {
    const push = decodeIncomingFrame(
      JSON.stringify({ event: "ping", sender: "local.beta", data: { n: 1 } }),
    );
    expect(push).not.toBeNull();
    if (push === null || !("event" in push)) {
      throw new Error("expected push frame");
    }
    expect(push.event).toBe("ping");
    expect(push.sender).toBe("local.beta");
    expect(push.data).toEqual({ n: 1 });

    const hostPush = decodeIncomingFrame(
      JSON.stringify({ event: "show", sender: null, data: { cause: "wake" } }),
    );
    expect(hostPush).not.toBeNull();
  });

  test("拒绝非法或结构不完整的帧", () => {
    const invalid = [
      "{oops",
      "null",
      "[]",
      "1",
      '"text"',
      JSON.stringify({ id: "1", ok: true, result: {} }),
      JSON.stringify({ id: 1, ok: true }),
      JSON.stringify({ id: 1, ok: false }),
      JSON.stringify({ id: 1, ok: false, error: null }),
      JSON.stringify({ id: 1, ok: false, error: { code: "X" } }),
      JSON.stringify({ event: 1, sender: null, data: null }),
      JSON.stringify({ event: "ping", sender: 1, data: null }),
      JSON.stringify({ event: "ping", sender: null }),
      JSON.stringify({ event: "ping", id: 1, sender: null, data: null }),
    ];
    for (const raw of invalid) {
      expect(decodeIncomingFrame(raw)).toBeNull();
    }
  });
});
