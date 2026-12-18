// 宿主 API 客户端单元测试：校验方法名、snake_case 入参与结果解包。

import { describe, expect, test } from "bun:test";
import type { PluginView } from "@shared/types/PluginView";
import type { PushFrame } from "@shared/types/PushFrame";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { createHostApi } from "@src/api/host";
import type { HostTransport } from "@src/api/transport";

interface RecordedCall {
  method: string;
  params: JsonValue;
}

// 构造记录请求参数的假传输层。
function createFakeTransport(responder: (method: string, params: JsonValue) => unknown): {
  transport: HostTransport;
  calls: RecordedCall[];
  emitPush: (frame: PushFrame) => void;
} {
  const calls: RecordedCall[] = [];
  let pushHandler: ((frame: PushFrame) => void) | null = null;
  const transport: HostTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ method, params });
      return responder(method, params) as T;
    },
    addOnOpen() {},
    setPushHandler(handler) {
      pushHandler = handler;
    },
  };
  return {
    transport,
    calls,
    emitPush: (frame) => {
      if (pushHandler !== null) {
        pushHandler(frame);
      }
    },
  };
}

// 宿主 API 方法封装：参数与返回值映射。
describe("createHostApi", () => {
  // 覆盖：工作区列表、登记、打开与关闭的参数和返回解包。
  test("工作区方法参数与返回值", async () => {
    const workspace: WorkspaceView = {
      workspace_id: "w-00",
      name: "demo",
      path: "/tmp/demo",
      last_opened_at: null,
      open_on_startup: false,
      open: false,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.list") {
        return { workspaces: [workspace] };
      }
      return { workspace: { ...workspace, open: method === "workspace.open" } };
    });
    const api = createHostApi(transport);
    expect(await api.listWorkspaces()).toEqual([workspace]);
    expect(await api.registerWorkspace("/tmp/demo", "demo", true)).toMatchObject({ name: "demo" });
    expect(await api.registerWorkspace("/tmp/demo")).toMatchObject({ name: "demo" });
    expect(await api.openWorkspace("w-00")).toMatchObject({ open: true });
    expect(await api.closeWorkspace("w-00")).toMatchObject({ open: false });
    expect(calls[0]).toEqual({ method: "workspace.list", params: {} });
    expect(calls[1]).toEqual({
      method: "workspace.register",
      params: { path: "/tmp/demo", name: "demo", open_on_startup: true },
    });
    expect(calls[2]).toEqual({
      method: "workspace.register",
      params: { path: "/tmp/demo", open_on_startup: false },
    });
    expect(calls[3]).toEqual({ method: "workspace.open", params: { workspace_id: "w-00" } });
    expect(calls[4]).toEqual({ method: "workspace.close", params: { workspace_id: "w-00" } });
  });

  // 覆盖：插件列表、收藏、启用、打开与关闭的参数和返回值。
  test("插件方法参数与返回值", async () => {
    const plugin: PluginView = {
      plugin_id: "local.demo",
      source: "local",
      plugin_name: "demo",
      title: "Demo",
      description: "",
      version: "1.0.0",
      icon: null,
      default_mode: "dock",
      installed: true,
      favorited: true,
      enabled: true,
      running: false,
      state: null,
      domain: "demo.local.w-00.localhost",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.list") {
        return { plugins: [plugin] };
      }
      return { plugin };
    });
    const api = createHostApi(transport);
    expect(await api.listPlugins("w-00")).toEqual([plugin]);
    expect(await api.setPluginFavorite("w-00", "local.demo", true)).toEqual(plugin);
    expect(await api.setPluginEnabled("w-00", "local.demo", false)).toEqual(plugin);
    expect(await api.openPlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.closePlugin("w-00", "local.demo")).toEqual(plugin);
    expect(calls[0]).toEqual({ method: "plugin.list", params: { workspace_id: "w-00" } });
    expect(calls[1]).toEqual({
      method: "plugin.set_favorite",
      params: { workspace_id: "w-00", plugin_id: "local.demo", favorited: true },
    });
    expect(calls[2]).toEqual({
      method: "plugin.set_enabled",
      params: { workspace_id: "w-00", plugin_id: "local.demo", enabled: false },
    });
    expect(calls[3]).toEqual({
      method: "plugin.open",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[4]).toEqual({
      method: "plugin.close",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
  });

  // 覆盖：推送帧映射为事件名与数据回调。
  test("推送事件映射", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const received: Array<{ event: string; workspace: unknown }> = [];
    api.onPush((event, data) => {
      const record = typeof data === "object" && data !== null && !Array.isArray(data) ? data : {};
      received.push({ event, workspace: record["workspace_id"] });
    });
    emitPush({
      event: "plugins-changed",
      sender: null,
      data: { workspace_id: "w-00" },
    } as unknown as PushFrame);
    expect(received).toEqual([{ event: "plugins-changed", workspace: "w-00" }]);
  });
});
