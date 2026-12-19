// 引导数据单元测试：覆盖解析校验、meta 默认值、只读快照与 camelCase 映射。

import { describe, expect, test } from "bun:test";
import { parsePluginBootstrap } from "@src/bootstrap";
import { toCogxInstance, toCogxMeta } from "@src/bootstrap";

const validRaw = JSON.stringify({
  role: "plugin",
  token: "0123456789abcdef0123456789abcdef",
  ws_url: "ws://cogx.localhost:51234/__cogxapi/ws",
  instance: {
    workspace_id: "w-00",
    plugin_id: "local.alpha",
    source: "local",
    plugin_name: "alpha",
    mode: "dock",
  },
});

// 引导数据解析：保留 wire 的 snake_case 字段，损坏或角色/字段不符返回 null。
describe("parsePluginBootstrap", () => {
  // 覆盖：解析合法引导数据并保留 snake_case 字段
  test("解析合法引导数据并保留 snake_case 字段", () => {
    const bootstrap = parsePluginBootstrap(validRaw);
    expect(bootstrap).not.toBeNull();
    if (bootstrap === null) {
      return;
    }
    expect(bootstrap.role).toBe("plugin");
    expect(bootstrap.token).toBe("0123456789abcdef0123456789abcdef");
    expect(bootstrap.ws_url).toBe("ws://cogx.localhost:51234/__cogxapi/ws");
    expect(bootstrap.instance.workspace_id).toBe("w-00");
    expect(bootstrap.instance.plugin_id).toBe("local.alpha");
    expect(bootstrap.instance.source).toBe("local");
    expect(bootstrap.instance.plugin_name).toBe("alpha");
    expect(bootstrap.instance.mode).toBe("dock");
  });

  // 覆盖：拒绝损坏 JSON 与非对象输入
  test("拒绝损坏 JSON 与非对象输入", () => {
    const inputs = ["{oops", "null", '"text"', "123", "true", "[]"];
    for (const raw of inputs) {
      expect(parsePluginBootstrap(raw)).toBeNull();
    }
  });

  // 覆盖：拒绝角色不符或字段缺失的引导数据
  test("拒绝角色不符或字段缺失的引导数据", () => {
    const cases: unknown[] = [
      { role: "host", token: "t", ws_url: "w", instance: {} },
      { role: "plugin", token: 1, ws_url: "w", instance: {} },
      { role: "plugin", token: "t", ws_url: null, instance: {} },
      { role: "plugin", token: "t", ws_url: "w", instance: null },
      { role: "plugin", token: "t", ws_url: "w", instance: [] },
      {
        role: "plugin",
        token: "t",
        ws_url: "w",
        instance: { workspace_id: "w-00", plugin_id: "local.a", source: "local", plugin_name: "a" },
      },
      {
        role: "plugin",
        token: "t",
        ws_url: "w",
        instance: {
          workspace_id: 1,
          plugin_id: "local.a",
          source: "local",
          plugin_name: "a",
          mode: "dock",
        },
      },
    ];
    for (const value of cases) {
      expect(parsePluginBootstrap(JSON.stringify(value))).toBeNull();
    }
  });
});

// 实例快照：对外 API 使用 camelCase 字段。
describe("toCogxInstance", () => {
  // 覆盖：映射为对外 camelCase 字段
  test("映射为对外 camelCase 字段", () => {
    const bootstrap = parsePluginBootstrap(validRaw);
    expect(bootstrap).not.toBeNull();
    if (bootstrap === null) {
      return;
    }
    expect(toCogxInstance(bootstrap)).toEqual({
      workspaceId: "w-00",
      pluginId: "local.alpha",
      source: "local",
      pluginName: "alpha",
      mode: "dock",
    });
  });
});

// 元数据快照：缺失 meta 落默认值，存在时映射为 camelCase 只读对象。
describe("toCogxMeta", () => {
  // 覆盖：缺失 meta 时使用兜底默认值，存在时映射为 camelCase 只读快照
  test("缺失 meta 时使用兜底默认值，存在时映射为 camelCase 只读快照", () => {
    const fallbackBootstrap = parsePluginBootstrap(validRaw);
    expect(fallbackBootstrap).not.toBeNull();
    if (fallbackBootstrap !== null) {
      const meta = toCogxMeta(fallbackBootstrap);
      expect(meta.title).toBe("alpha");
      expect(meta.defaultMode).toBe("dock");
      expect(meta.navbar).toBe(false);
      expect(meta.solo.width).toBe(360);
      expect(meta.solo.minWidth).toBe(200);
    }

    const rawWithMeta = JSON.stringify({
      role: "plugin",
      token: "0123456789abcdef0123456789abcdef",
      ws_url: "ws://cogx.localhost:51234/__cogxapi/ws",
      instance: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        source: "local",
        plugin_name: "alpha",
        mode: "dock",
      },
      meta: {
        title: "番茄钟",
        description: "专注",
        version: "1.2.3",
        keywords: ["番茄", "专注"],
        icon: "./icon.png",
        default_mode: "solo",
        navbar: false,
        solo: {
          width: 320,
          height: 400,
          min_width: 220,
          min_height: 220,
          frame: true,
          transparent: true,
        },
        permissions: {
          network: [{ host: "api.example.com", reason: "同步" }],
          workspace: [{ access: "read", reason: null }],
        },
        config: { minutes: { type: "number", default: 25 } },
      },
    });
    const parsed = parsePluginBootstrap(rawWithMeta);
    expect(parsed).not.toBeNull();
    if (parsed === null) {
      return;
    }
    const meta = toCogxMeta(parsed);
    expect(meta.title).toBe("番茄钟");
    expect(meta.keywords).toEqual(["番茄", "专注"]);
    expect(meta.defaultMode).toBe("solo");
    expect(meta.navbar).toBe(false);
    expect(meta.solo).toEqual({
      width: 320,
      height: 400,
      minWidth: 220,
      minHeight: 220,
      frame: true,
      transparent: true,
    });
    expect(meta.permissions.network).toEqual([{ host: "api.example.com", reason: "同步" }]);
    expect(meta.config).toEqual({ minutes: { type: "number", default: 25 } });
  });
});
