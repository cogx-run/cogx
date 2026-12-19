// 宿主前端 JSON 帧编解码单元测试。

import { describe, expect, test } from "bun:test";
import type { RequestFrame } from "@shared/types/RequestFrame";
import { decodeIncomingFrame, encodeRequestFrame } from "@shared/protocol/codec";

// 覆盖：请求头编码与入站响应/推送结构校验。
describe("宿主 JSON 帧编解码", () => {
  // 覆盖：请求帧输出固定信封字段。
  test("编码请求帧", () => {
    const frame: RequestFrame = {
      id: 3,
      token: "t",
      method: "workspace.list",
      params: {},
    };
    expect(JSON.parse(encodeRequestFrame(frame))).toEqual({
      id: 3,
      token: "t",
      method: "workspace.list",
      params: {},
    });
  });

  // 覆盖：区分推送、成功响应与失败响应，拒绝残缺结构。
  test("解析入站帧并拒绝非法结构", () => {
    const push = decodeIncomingFrame(
      JSON.stringify({ event: "plugins-changed", sender: null, data: { workspace_id: "w-00" } }),
    );
    expect(push).not.toBeNull();
    if (push !== null && "event" in push) {
      expect(push.event).toBe("plugins-changed");
    }

    const ok = decodeIncomingFrame(JSON.stringify({ id: 1, ok: true, result: { workspaces: [] } }));
    expect(ok).not.toBeNull();
    const error = decodeIncomingFrame(
      JSON.stringify({ id: 2, ok: false, error: { code: "NOT_FOUND", message: "missing" } }),
    );
    expect(error).not.toBeNull();

    const invalid = [
      "{oops",
      "null",
      JSON.stringify({ id: 1, ok: true }),
      JSON.stringify({ id: 1, ok: false, error: {} }),
      JSON.stringify({ event: "x", sender: 1, data: null }),
    ];
    for (const raw of invalid) {
      expect(decodeIncomingFrame(raw)).toBeNull();
    }
  });
});
