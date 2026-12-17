import { describe, expect, test } from "bun:test";
import { parsePluginBootstrap } from "@src/bootstrap";
import { toCogxInstance } from "@src/bootstrap";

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

describe("parsePluginBootstrap", () => {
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

  test("拒绝损坏 JSON 与非对象输入", () => {
    const inputs = ["{oops", "null", '"text"', "123", "true", "[]"];
    for (const raw of inputs) {
      expect(parsePluginBootstrap(raw)).toBeNull();
    }
  });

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

describe("toCogxInstance", () => {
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
