// 插件窗口装配单元测试：覆盖 window.cogx 形状冻结、推送分发顺序与二进制载荷透传。

import { describe, expect, test } from "bun:test";
import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createCogxWindow } from "@src/app";
import type { PluginTransport } from "@src/transport/types";

interface RecordedRequest {
  method: string;
  params: JsonValue;
}

interface FakeTransport {
  transport: PluginTransport;
  requests: RecordedRequest[];
  emitPush: (frame: PushFrame, payload?: ArrayBuffer | null) => void;
}

// 构造记录请求与推送分发的假传输层。
function createFakeTransport(): FakeTransport {
  const requests: RecordedRequest[] = [];
  let pushHandler: ((frame: PushFrame, payload: ArrayBuffer | null) => void) | null = null;
  const transport: PluginTransport = {
    start() {},
    dispose() {},
    request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      requests.push({ method, params });
      return Promise.resolve({ ok: true } as unknown as T);
    },
    async requestWithPayload<T = JsonValue>() {
      return { result: { ok: true } as unknown as T, payload: null };
    },
    async requestBinary<T = JsonValue>() {
      return { ok: true } as unknown as T;
    },
    async requestWithPayloadBinary<T = JsonValue>() {
      return { result: { ok: true } as unknown as T, payload: null };
    },
    addOnOpen() {
      return () => {};
    },
    setPushHandler(handler) {
      pushHandler = handler;
    },
  };
  return {
    transport,
    requests,
    emitPush: (frame, payload = null) => {
      if (pushHandler !== null) {
        pushHandler(frame, payload);
      }
    },
  };
}

// 构造与 Rust PluginBootstrap 契约一致的完整引导数据。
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
      mode: "dock",
    },
    meta: {
      title: "Alpha",
      description: "demo",
      version: "1.2.3",
      keywords: ["k"],
      author: "",
      icon: null,
      default_mode: "dock",
      navbar: true,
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
      config: { key: "value" },
      shortcuts: [],
    },
    language: "zh-cn",
    auth: {
      network: [],
      workspace: { read: [], write: [] },
      csp: { static: false },
      quota_mb: 1024,
    },
    config: { key: "value" },
    navbar_enabled: true,
    developer_mode: false,
  };
}

// 构造推送帧；binary 默认 false。
function pushFrame(event: string, data: JsonValue, sender = "CogX", binary = false): PushFrame {
  return { event, sender, data, binary } as PushFrame;
}

// 窗口装配：对外对象冻结与推送分发顺序。
describe("createCogxWindow", () => {
  // 覆盖：装配只读 window.cogx 并冻结根对象与 instance/meta
  test("装配 window.cogx 并冻结对外对象", () => {
    const fake = createFakeTransport();
    const services = createCogxWindow(fake.transport, createBootstrap(), {
      isTop: true,
      getVisible: () => true,
    });
    expect(Object.isFrozen(services.cogx)).toBe(true);
    expect(Object.isFrozen(services.cogx.instance)).toBe(true);
    expect(Object.isFrozen(services.cogx.meta)).toBe(true);
    expect(Object.isFrozen(services.cogx.storage)).toBe(true);
    expect(Object.isFrozen(services.cogx.workspace)).toBe(true);
    expect(Object.isFrozen(services.cogx.plugin)).toBe(true);
    expect(Object.isFrozen(services.cogx.timer)).toBe(true);
    expect(Object.isFrozen(services.cogx.window)).toBe(true);
    expect(Object.isFrozen(services.cogx.shortcuts)).toBe(true);
    expect(Object.keys(services.cogx).sort()).toEqual([
      "config",
      "confirm",
      "emit",
      "fetch",
      "instance",
      "meta",
      "notify",
      "off",
      "on",
      "openUrl",
      "plugin",
      "requestAuth",
      "shortcuts",
      "storage",
      "timer",
      "window",
      "workspace",
    ]);
    expect(services.cogx.instance.language).toBe("zh-cn");
    expect(services.cogx.instance.auth).toEqual({
      network: [],
      workspace: { read: [], write: [] },
      csp: { static: false },
      quotaMb: 1024,
    });
    expect(services.cogx.config).toEqual({ key: "value" });
    expect(Object.isFrozen(services.cogx.config)).toBe(true);
    expect(Object.keys(services.cogx.timer).sort()).toEqual(["after", "at", "clear", "every"]);
    expect(Object.keys(services.cogx.plugin).sort()).toEqual(["exit", "run"]);
    expect(services.cogx.instance.workspaceId).toBe("w-00");
    expect(services.cogx.instance.pluginId).toBe("local.alpha");
    expect(services.cogx.instance.source).toBe("local");
    expect(services.cogx.instance.pluginName).toBe("alpha");
    expect(services.cogx.instance.mode).toBe("dock");
    expect(services.cogx.meta.defaultMode).toBe("dock");
    expect(services.cogx.meta.config).toEqual({ key: "value" });
  });

  // 覆盖：推送先由定时器与内部保留事件消费，再分发给插件订阅，二进制载荷直接透传
  test("推送按定时器、内部、事件顺序分发且二进制载荷透传", async () => {
    const fake = createFakeTransport();
    const services = createCogxWindow(fake.transport, createBootstrap(), {
      isTop: true,
      getVisible: () => true,
    });
    const pluginEvents: Array<{ event: string; data: JsonValue | ArrayBuffer }> = [];
    await services.cogx.on({
      event: "sample",
      handler: (context) => {
        pluginEvents.push({ event: context.event, data: context.data });
      },
    });
    const timerFires: Array<{ now: number; elapsed: number; missed: number }> = [];
    await services.cogx.timer.after({
      ms: 100,
      handler: (context) => {
        timerFires.push(context);
      },
    });

    fake.emitPush(pushFrame("_cogx_timer", { id: 1, now: 1000, elapsed: 100, missed: 0 }));
    expect(timerFires).toEqual([{ now: 1000, elapsed: 100, missed: 0 }]);
    expect(pluginEvents).toHaveLength(0);

    fake.emitPush(pushFrame("_cogx_unknown", { seq: 5 }));
    expect(pluginEvents).toHaveLength(0);
    expect(fake.requests.find((item) => item.method === "internal.pong")).toBeUndefined();

    fake.emitPush(pushFrame("sample", { n: 1 }, "local.beta"));
    expect(pluginEvents).toEqual([{ event: "sample", data: { n: 1 } }]);

    // 内部保留事件不能通过 cogx.on 订阅；直接推送也不进入插件回调
    let rejected: unknown = null;
    try {
      await services.cogx.on({
        event: "_cogx_inject",
        handler: () => {},
      });
    } catch (error) {
      rejected = error;
    }
    expect(rejected).not.toBeNull();
    expect(pluginEvents).toEqual([{ event: "sample", data: { n: 1 } }]);

    // 实例变化推送先更新 cogx.instance，再投递给插件订阅
    await services.cogx.on({
      event: "instance-change",
      handler: (context) => {
        pluginEvents.push({ event: context.event, data: context.data });
      },
    });
    fake.emitPush(pushFrame("instance-change", { changes: ["language"], language: "en" }));
    expect(services.cogx.instance.language).toBe("en");
    expect(pluginEvents).toHaveLength(2);
    expect(pluginEvents[1]).toEqual({
      event: "instance-change",
      data: { changes: ["language"], language: "en" },
    });
    // 非法语言值被忽略，保持上次有效语言
    fake.emitPush(pushFrame("instance-change", { changes: ["language"], language: "system" }));
    expect(services.cogx.instance.language).toBe("en");
    pluginEvents.splice(1);
    // 授权变化推送更新 instance.auth，并通知订阅者重新读取
    fake.emitPush(
      pushFrame("instance-change", {
        changes: ["auth"],
        auth: {
          network: ["api.example.com"],
          workspace: { read: ["notes"], write: [] },
          csp: { static: true },
          quota_mb: 2048,
        },
      }),
    );
    expect(services.cogx.instance.auth).toEqual({
      network: ["api.example.com"],
      workspace: { read: ["notes"], write: [] },
      csp: { static: true },
      quotaMb: 2048,
    });
    expect(services.cogx.instance.auth.network).toContain("api.example.com");
    expect(pluginEvents).toHaveLength(2);
    pluginEvents.splice(1);

    // 内部配置快照刷新 cogx.config 且不进入插件订阅；随后的公开 config-change 事件照常分发
    await services.cogx.on({
      event: "config-change",
      handler: (context) => {
        pluginEvents.push({ event: context.event, data: context.data });
      },
    });
    fake.emitPush(pushFrame("_cogx_config", { config: { key: "next" } }));
    expect(services.cogx.config).toEqual({ key: "next" });
    expect(pluginEvents).toHaveLength(1);
    fake.emitPush(pushFrame("config-change", { changes: ["key"] }));
    expect(pluginEvents[1]).toEqual({ event: "config-change", data: { changes: ["key"] } });
    pluginEvents.splice(1);

    // 插件启停 API 走 plugin.run / plugin.exit，并校验 target 类型
    await services.cogx.plugin.run({ target: "local.beta" });
    expect(fake.requests.find((item) => item.method === "plugin.run")?.params).toEqual({
      target: "local.beta",
    });
    await services.cogx.plugin.exit();
    expect(fake.requests.find((item) => item.method === "plugin.exit")).toBeDefined();

    const payload = new Uint8Array([1, 2, 3]).buffer;
    fake.emitPush(pushFrame("sample", null, "local.beta", true), payload);
    expect(pluginEvents).toHaveLength(2);
    const binaryData: unknown = pluginEvents[1].data;
    expect(binaryData instanceof ArrayBuffer).toBe(true);
    if (binaryData instanceof ArrayBuffer) {
      expect(Array.from(new Uint8Array(binaryData))).toEqual([1, 2, 3]);
    }
  });
});
