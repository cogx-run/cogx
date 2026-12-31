// 引导数据单元测试：覆盖结构校验、只读快照与 camelCase 映射。

import { describe, expect, test } from "bun:test";
import type { PluginMeta } from "@cogx/shared/types/PluginMeta";
import type { CogxMeta } from "@src/bootstrap";
import { parsePluginBootstrap } from "@src/bootstrap";
import { toCogxInstance, toCogxMeta } from "@src/bootstrap";

// 字段对照表：Rust PluginMeta 新增字段时这里必须同步，否则类型检查会失败。
const metaKeyMap: Record<keyof PluginMeta, keyof CogxMeta> = {
  title: "title",
  description: "description",
  version: "version",
  keywords: "keywords",
  author: "author",
  icon: "icon",
  default_mode: "defaultMode",
  navbar: "navbar",
  solo: "solo",
  weblet: "weblet",
  permissions: "permissions",
  config: "config",
  shortcuts: "shortcuts",
};

const validInstance = {
  workspace_id: "w-00",
  plugin_id: "local.alpha",
  source: "local",
  plugin_name: "alpha",
  mode: "dock",
};

const validMeta = {
  title: "alpha",
  description: "",
  version: "0.0.0",
  keywords: [],
  author: "",
  icon: null,
  default_mode: "dock",
  navbar: false,
  solo: {
    width: 360,
    height: 480,
    min_width: 200,
    min_height: 200,
    titlebar: true,
    resizable: true,
    transparent: false,
  },
  weblet: null,
  permissions: {
    network: [],
    workspace: [],
    csp: { static: null },
  },
  config: {},
  shortcuts: [],
};

const validRaw = JSON.stringify({
  role: "plugin",
  transport: "ws",
  token: "0123456789abcdef0123456789abcdef",
  ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
  instance: validInstance,
  meta: validMeta,
  language: "en",
  auth: {
    network: ["api.example.com"],
    workspace: { read: ["notes"], write: [] },
    csp: { static: false },
    quota_mb: 1024,
  },
  config: {},
  navbar_enabled: false,
  developer_mode: false,
});

// 包裹一份 meta 生成完整引导 JSON，方便构造异常用例。
function rawWithMeta(meta: unknown): string {
  return JSON.stringify({
    role: "plugin",
    transport: "ws",
    token: "t",
    ws_url: "w",
    instance: validInstance,
    meta,
    language: "en",
    auth: {
      network: [],
      workspace: { read: [], write: [] },
      csp: { static: false },
      quota_mb: 1024,
    },
    config: {},
    navbar_enabled: false,
    developer_mode: false,
  });
}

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
    expect(bootstrap.transport).toBe("ws");
    expect(bootstrap.token).toBe("0123456789abcdef0123456789abcdef");
    expect(bootstrap.ws_url).toBe("ws://cogx.localhost:51234/__plugin_api/ws");
    expect(bootstrap.instance.workspace_id).toBe("w-00");
    expect(bootstrap.instance.plugin_id).toBe("local.alpha");
    expect(bootstrap.instance.source).toBe("local");
    expect(bootstrap.instance.plugin_name).toBe("alpha");
    expect(bootstrap.instance.mode).toBe("dock");
    expect(bootstrap.meta.title).toBe("alpha");
    expect(bootstrap.language).toBe("en");
    expect(bootstrap.auth.network).toEqual(["api.example.com"]);
    expect(bootstrap.auth.quota_mb).toBe(1024);
  });

  // 覆盖：壁纸模式复用统一插件页，引导数据中的 wallpaper 形态必须被接受
  test("接受壁纸模式的引导数据", () => {
    const raw = JSON.stringify({
      role: "plugin",
      transport: "ws",
      token: "0123456789abcdef0123456789abcdef",
      ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
      instance: { ...validInstance, mode: "wallpaper" },
      meta: validMeta,
      language: "en",
      auth: {
        network: [],
        workspace: { read: [], write: [] },
        csp: { static: false },
        quota_mb: 1024,
      },
      config: {},
      navbar_enabled: false,
      developer_mode: false,
    });
    const bootstrap = parsePluginBootstrap(raw);
    expect(bootstrap).not.toBeNull();
    expect(bootstrap?.instance.mode).toBe("wallpaper");
  });

  // 覆盖：缺失或非法语言、授权、配置与导航栏字段时拒绝引导数据，不在插件侧补默认值
  test("缺失或非法契约字段拒绝引导数据", () => {
    const base = {
      role: "plugin",
      transport: "ws",
      token: "t",
      ws_url: "w",
      instance: validInstance,
      meta: validMeta,
      language: "zh-cn",
      auth: {
        network: [],
        workspace: { read: [], write: [] },
        csp: { static: false },
        quota_mb: 1024,
      },
      config: {},
      navbar_enabled: false,
      developer_mode: false,
    };
    const cases: unknown[] = [
      { ...base, language: undefined },
      { ...base, language: "system" },
      { ...base, meta: null },
      { ...base, auth: [] },
      { ...base, config: "bad" },
      { ...base, navbar_enabled: "yes" },
      { ...base, developer_mode: "yes" },
    ];
    for (const value of cases) {
      expect(parsePluginBootstrap(JSON.stringify(value))).toBeNull();
    }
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
      {
        role: "host",
        transport: "ws",
        token: "t",
        ws_url: "w",
        instance: validInstance,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: 1,
        ws_url: "w",
        instance: validInstance,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "t",
        ws_url: null,
        instance: validInstance,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "t",
        ws_url: "w",
        instance: null,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "t",
        ws_url: "w",
        instance: [],
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "t",
        ws_url: "w",
        instance: {
          workspace_id: "w-00",
          plugin_id: "local.a",
          source: "local",
          plugin_name: "a",
        },
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "t",
        ws_url: "w",
        instance: { ...validInstance, workspace_id: 1 },
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "t",
        ws_url: "w",
        instance: { ...validInstance, mode: "popup" },
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "http",
        token: "t",
        ws_url: "w",
        instance: validInstance,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ipc",
        token: "t",
        ws_url: 1,
        instance: validInstance,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ipc",
        token: "0123456789abcdef0123456789abcdef",
        ws_url: null,
        instance: validInstance,
        meta: validMeta,
      },
      {
        role: "plugin",
        transport: "ws",
        token: "",
        ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
        instance: validInstance,
        meta: validMeta,
      },
    ];
    for (const value of cases) {
      expect(parsePluginBootstrap(JSON.stringify(value))).toBeNull();
    }
  });

  // 覆盖：IPC 引导数据允许 ws_url 为 null
  test("解析 ipc 引导数据", () => {
    const raw = JSON.stringify({
      role: "plugin",
      transport: "ipc",
      token: "",
      ws_url: null,
      instance: validInstance,
      meta: validMeta,
      language: "zh-cn",
      auth: {
        network: [],
        workspace: { read: [], write: [] },
        csp: { static: false },
        quota_mb: 1024,
      },
      config: {},
      navbar_enabled: true,
      developer_mode: false,
    });
    const bootstrap = parsePluginBootstrap(raw);
    expect(bootstrap).not.toBeNull();
    if (bootstrap === null) {
      return;
    }
    expect(bootstrap.transport).toBe("ipc");
    expect(bootstrap.ws_url).toBeNull();
  });

  // 覆盖：meta 不是对象时拒绝引导数据；结构完整的 meta 原样保留，不在插件侧重算默认值
  test("只校验 meta 顶层对象，不重算默认值", () => {
    expect(parsePluginBootstrap(rawWithMeta(null))).toBeNull();
    const customMeta = { ...validMeta, title: "自定义标题", config: { minutes: 25 } };
    const parsed = parsePluginBootstrap(rawWithMeta(customMeta));
    expect(parsed).not.toBeNull();
    if (parsed === null) {
      return;
    }
    expect(parsed.meta.title).toBe("自定义标题");
    expect(parsed.meta.config).toEqual({ minutes: 25 });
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
    const instance = toCogxInstance(
      bootstrap,
      () => "en",
      () => ({
        network: Object.freeze(["api.example.com"]),
        workspace: Object.freeze({
          read: Object.freeze(["notes"]),
          write: Object.freeze([]),
        }),
        csp: Object.freeze({ static: true }),
        quotaMb: 1024,
      }),
    );
    expect(instance).toEqual({
      workspaceId: "w-00",
      pluginId: "local.alpha",
      source: "local",
      pluginName: "alpha",
      mode: "dock",
      language: "en",
      auth: {
        network: ["api.example.com"],
        workspace: { read: ["notes"], write: [] },
        csp: { static: true },
        quotaMb: 1024,
      },
    });
  });
});

// 元数据快照：wire 字段映射为 camelCase 只读对象。
describe("toCogxMeta", () => {
  // 覆盖：映射完整 meta 为 camelCase 只读快照
  test("映射完整 meta 为 camelCase 只读快照", () => {
    const rawWithFullMeta = JSON.stringify({
      role: "plugin",
      transport: "ws",
      token: "0123456789abcdef0123456789abcdef",
      ws_url: "ws://cogx.localhost:51234/__plugin_api/ws",
      instance: validInstance,
      meta: {
        title: "番茄钟",
        description: "专注",
        version: "1.2.3",
        keywords: ["番茄", "专注"],
        author: "墨七",
        icon: "./icon.png",
        default_mode: "solo",
        navbar: false,
        solo: {
          width: 320,
          height: 400,
          min_width: 220,
          min_height: 220,
          titlebar: true,
          resizable: false,
          transparent: true,
        },
        weblet: {
          url: "https://example.com",
          user_agent: "DemoAgent/1.0",
          open_external: ["example.com", "*.assets.example.com"],
        },
        permissions: {
          network: [{ host: "api.example.com", reason: "同步" }],
          workspace: [{ access: "read", reason: null }],
          csp: { static: { reason: "显示远程封面与字体" } },
        },
        config: { minutes: { type: "number", default: 25 } },
      },
      language: "zh-cn",
      auth: {
        network: [],
        workspace: { read: [], write: [] },
        csp: { static: false },
        quota_mb: 1024,
      },
      config: {},
      navbar_enabled: false,
      developer_mode: false,
    });
    const parsed = parsePluginBootstrap(rawWithFullMeta);
    expect(parsed).not.toBeNull();
    if (parsed === null) {
      return;
    }
    const meta = toCogxMeta(parsed);
    expect(meta.title).toBe("番茄钟");
    expect(meta.keywords).toEqual(["番茄", "专注"]);
    expect(meta.author).toBe("墨七");
    expect(meta.defaultMode).toBe("solo");
    expect(meta.navbar).toBe(false);
    expect(meta.icon).toBe("./icon.png");
    expect(meta.solo).toEqual({
      width: 320,
      height: 400,
      minWidth: 220,
      minHeight: 220,
      titlebar: true,
      resizable: false,
      transparent: true,
    });
    expect(meta.permissions.network).toEqual([{ host: "api.example.com", reason: "同步" }]);
    expect(meta.permissions.workspace).toEqual([{ access: "read", reason: null }]);
    expect(meta.permissions.csp).toEqual({
      static: { reason: "显示远程封面与字体" },
    });
    expect(meta.config).toEqual({ minutes: { type: "number", default: 25 } });
    expect(meta.weblet).toEqual({
      url: "https://example.com",
      userAgent: "DemoAgent/1.0",
      openExternal: ["example.com", "*.assets.example.com"],
    });
    expect(Object.isFrozen(meta.keywords)).toBe(true);
    expect(Object.isFrozen(meta.solo)).toBe(true);
    expect(Object.isFrozen(meta.permissions)).toBe(true);
    expect(Object.isFrozen(meta.weblet)).toBe(true);
    // 每个 Rust 元数据字段都必须在对外快照里有对应键。
    for (const targetKey of Object.values(metaKeyMap)) {
      expect(targetKey in meta).toBe(true);
    }
  });
});
