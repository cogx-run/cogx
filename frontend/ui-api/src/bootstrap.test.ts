// 宿主页引导数据解析单元测试。

import { describe, expect, test } from "bun:test";
import { parseHostBootstrap } from "@cogx/ui-api/bootstrap";

// 覆盖：合法 host 引导数据保留 token 与 ws_url。
describe("parseHostBootstrap", () => {
  // 覆盖：合法 host 引导数据保留 token、ws_url 与当前语言，缺失语言为 null。
  test("解析合法 host 引导数据", () => {
    const parsed = parseHostBootstrap(
      JSON.stringify({
        role: "host",
        token: "0123456789abcdef0123456789abcdef",
        ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
        language: "zh-cn",
      }),
    );
    expect(parsed).toEqual({
      role: "host",
      token: "0123456789abcdef0123456789abcdef",
      ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
      language: "zh-cn",
    });
    const missing = parseHostBootstrap(
      JSON.stringify({
        role: "host",
        token: "0123456789abcdef0123456789abcdef",
        ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
      }),
    );
    expect(missing?.language).toBeNull();
    const invalid = parseHostBootstrap(
      JSON.stringify({
        role: "host",
        token: "t",
        ws_url: "w",
        language: "system",
      }),
    );
    expect(invalid?.language).toBeNull();
  });

  // 覆盖：角色不符、字段缺失与损坏 JSON 一律返回 null。
  test("拒绝插件角色、缺失字段与损坏 JSON", () => {
    const invalid = [
      "{oops",
      "null",
      "[]",
      JSON.stringify({ role: "plugin", token: "t", ws_url: "w" }),
      JSON.stringify({ role: "host", token: "", ws_url: "w" }),
      JSON.stringify({ role: "host", token: "t", ws_url: "" }),
      JSON.stringify({ role: "host", token: "t" }),
    ];
    for (const raw of invalid) {
      expect(parseHostBootstrap(raw)).toBeNull();
    }
  });
});
