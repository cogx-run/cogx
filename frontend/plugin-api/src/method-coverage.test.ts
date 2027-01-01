// 插件方法覆盖校验：Rust 方法注册表导出的每个公开方法，都必须由 window.cogx 对应 API 以正确的 wire 名调用。

import { describe, expect, test } from "bun:test";
import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import { PLUGIN_PUBLIC_METHODS } from "@cogx/shared/types/methods";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import { createCogxWindow } from "@src/app";
import type { PluginTransport } from "@src/transport/types";

// 记录所有经传输层发出的 wire 方法名；响应形状不完整时允许 API 抛错，只关心方法是否被调用。
function createRecordingTransport(called: Set<string>): PluginTransport {
  const record = (method: string): void => {
    called.add(method);
  };
  return {
    start() {},
    dispose() {},
    request<T = JsonValue>(method: string): Promise<T> {
      record(method);
      const result: Record<string, unknown> = {
        ok: true,
        content: "x",
        entries: [],
        truncated: false,
        used: 0,
        quota: 1024,
        id: 1,
        used_bytes: 0,
        quota_bytes: 1024,
      };
      return Promise.resolve(result as unknown as T);
    },
    async requestWithPayload<T = JsonValue>(method: string) {
      record(method);
      return {
        result: { ok: true, confirmed: false, status: 200, headers: {} } as unknown as T,
        payload: null,
      };
    },
    async requestBinary<T = JsonValue>(method: string) {
      record(method);
      return { ok: true } as unknown as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(method: string) {
      record(method);
      return { result: { ok: true, status: 200, headers: {} } as unknown as T, payload: null };
    },
    addOnOpen() {
      return () => {};
    },
    setPushHandler(_handler: (frame: PushFrame, payload: ArrayBuffer | null) => void) {},
  };
}

// 构造与 Rust PluginBootstrap 契约一致的最小引导数据。
function createBootstrap(): PluginBootstrap {
  return {
    role: "plugin",
    transport: "ws",
    token: "token",
    ws_url: "ws://host/ws",
    instance: {
      workspace_id: "w-00",
      plugin_id: "local.alpha",
      source: "local",
      plugin_name: "alpha",
      mode: "solo",
    },
    meta: {
      title: "Alpha",
      description: "demo",
      version: "1.2.3",
      keywords: ["k"],
      author: "",
      icon: null,
      default_mode: "solo",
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
      permissions: { network: [], workspace: [], csp: { static: null } },
      config: {},
      shortcuts: [],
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
  };
}

/// 测试用插件页地址：给 fetch 相对地址解析提供基准，避免依赖真实 window。
const PLUGIN_BASE_HREF = "http://alpha.local.w-00.localhost/";

type PublicMethod = (typeof PLUGIN_PUBLIC_METHODS)[number];
type Invoker = () => unknown;

// 把每个公开方法映射到一个真实的 window.cogx 调用；Rust 新增方法时这里会缺项而失败。
function buildInvokers(
  cogx: ReturnType<typeof createCogxWindow>["cogx"],
): Record<PublicMethod, Invoker> {
  return {
    "events.on": () => cogx.on({ event: "sample", handler: () => {} }),
    "events.off": () => cogx.off({ id: 1 }),
    "events.emit": () => cogx.emit({ event: "sample", data: { ok: true } }),
    "storage.read": () => cogx.storage.read({ path: "a.txt" }),
    "storage.write": () => cogx.storage.write({ path: "a.txt", content: "hello" }),
    "storage.list": () => cogx.storage.list({ path: "" }),
    "storage.delete": () => cogx.storage.delete({ path: "a.txt" }),
    "storage.usage": () => cogx.storage.usage(),
    "workspace.read": () => cogx.workspace.read({ path: "notes/a.txt" }),
    "workspace.write": () => cogx.workspace.write({ path: "notes/a.txt", content: "hello" }),
    "workspace.list": () => cogx.workspace.list({ path: "notes" }),
    "workspace.delete": () => cogx.workspace.delete({ path: "notes/a.txt" }),
    "timer.every": () => cogx.timer.every({ ms: 1000, handler: () => {} }),
    "timer.after": () => cogx.timer.after({ ms: 1000, handler: () => {} }),
    "timer.at": () => cogx.timer.at({ time: Date.now() + 1000, handler: () => {} }),
    "timer.clear": () => cogx.timer.clear({ id: 1 }),
    "window.minimize": () => cogx.window.minimize(),
    "window.toggle_maximize": () => cogx.window.toggleMaximize(),
    "window.toggle_fullscreen": () => cogx.window.toggleFullscreen(),
    "window.close": () => cogx.window.close(),
    "window.state": () => cogx.window.getState(),
    notify: () => cogx.notify({ title: "t", body: "b" }),
    confirm: () => cogx.confirm({ title: "t", message: "m" }),
    open_url: () => cogx.openUrl({ url: "https://cogx.run" }),
    request_auth: () => cogx.requestAuth(),
    "plugin.run": () => cogx.plugin.run({ target: "local.beta" }),
    "plugin.exit": () => cogx.plugin.exit(),
    fetch: () => cogx.fetch({ url: "https://example.com/data.json" }),
  };
}

describe("PLUGIN_PUBLIC_METHODS 覆盖", () => {
  // 覆盖：Rust 导出的公开方法清单与调用表一一对应，无遗漏、无多余。
  test("调用表与生成的方法清单完全一致", () => {
    const called = new Set<string>();
    const services = createCogxWindow(createRecordingTransport(called), createBootstrap(), {
      isTop: true,
      getVisible: () => true,
      baseHref: PLUGIN_BASE_HREF,
    });
    const invokers = buildInvokers(services.cogx);
    expect(Object.keys(invokers).sort()).toEqual([...PLUGIN_PUBLIC_METHODS].sort());
  });

  // 覆盖：每个公开方法通过 window.cogx 调用时都会以同名 wire 方法经传输层发出。
  test("每个公开方法都通过对应 wire 名发出请求", async () => {
    const called = new Set<string>();
    const services = createCogxWindow(createRecordingTransport(called), createBootstrap(), {
      isTop: true,
      getVisible: () => true,
      baseHref: PLUGIN_BASE_HREF,
    });
    const invokers = buildInvokers(services.cogx);
    const missing: string[] = [];
    for (const method of PLUGIN_PUBLIC_METHODS) {
      called.clear();
      try {
        await invokers[method]();
      } catch {
        // 假传输层的响应形状不完整时 API 可能抛错；只要 wire 方法已发出即可。
      }
      if (!called.has(method)) {
        missing.push(method);
      }
    }
    expect(missing).toEqual([]);
    services.cogx.off({ id: 1 });
  });
});
