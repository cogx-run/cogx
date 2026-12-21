// 宿主 API 客户端单元测试：校验参数映射与返回值解包。

import { describe, expect, test } from "bun:test";
import type { PluginView } from "@shared/types/PluginView";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import { createHostApi } from "@host-api/host";
import { createFakeTransport } from "@host-api/host/test-support";

describe("createHostApi", () => {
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
      icon_data_url: null,
      default_mode: "dock",
      is_weblet: false,
      navbar: false,
      configurable: false,
      open_with_workspace: false,
      authorized_network: false,
      authorized_workspace: false,
      code_bytes: 0,
      data_bytes: 0,
      installed: true,
      favorited: true,
      enabled: true,
      auto_reload: false,
      running: false,
      running_mode: null,
      running_preset_id: null,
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
    expect(await api.setPluginAutoReload("w-00", "local.demo", true)).toEqual(plugin);
    expect(await api.setPluginNavbar("w-00", "local.demo", true)).toEqual(plugin);
    expect(await api.openPlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.closePlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.clonePlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.clonePlugin("w-00", "local.demo", true)).toEqual(plugin);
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
      method: "plugin.set_auto_reload",
      params: { workspace_id: "w-00", plugin_id: "local.demo", auto_reload: true },
    });
    expect(calls[4]).toEqual({
      method: "plugin.set_navbar",
      params: { workspace_id: "w-00", plugin_id: "local.demo", navbar: true },
    });
    expect(calls[5]).toEqual({
      method: "plugin.open",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[6]).toEqual({
      method: "plugin.close",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[7]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: false },
    });
    expect(calls[8]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: true },
    });
  });
  // 覆盖：运行中插件列表、外观局部更新、形态切换、居中与调试开关的参数与解包。
  test("运行中插件窗口方法参数与返回值", async () => {
    const running: RunningPluginView = {
      plugin_id: "local.demo",
      title: "Demo",
      mode: "solo",
      is_weblet: false,
      state: "ready",
      started_at: 1000,
      preset_id: null,
      solo_window: {
        x: 0,
        y: 0,
        width: 360,
        height: 480,
        always_on_top: false,
        click_through: false,
        frame: false,
        opacity: 1,
        background_color: null,
      },
      devtools_open: false,
      memory_bytes: null,
    };
    const plugin: PluginView = {
      plugin_id: "local.demo",
      source: "local",
      plugin_name: "demo",
      title: "Demo",
      description: "",
      version: "1.0.0",
      icon: null,
      icon_data_url: null,
      default_mode: "dock",
      is_weblet: false,
      navbar: false,
      configurable: false,
      open_with_workspace: false,
      authorized_network: false,
      authorized_workspace: false,
      code_bytes: 0,
      data_bytes: 0,
      installed: true,
      favorited: true,
      enabled: true,
      auto_reload: false,
      running: true,
      running_mode: "dock",
      running_preset_id: null,
      state: "loading",
      domain: "demo.local.w-00.localhost",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.running_list") {
        return { plugins: [running] };
      }
      if (method === "plugin.switch_mode") {
        return { plugin };
      }
      return { plugin: running };
    });
    const api = createHostApi(transport);
    expect(await api.listRunningPlugins("w-00")).toEqual([running]);
    expect(
      await api.setWindowAppearance("w-00", "local.demo", {
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.5,
        background_color: "#112233",
      }),
    ).toEqual(running);
    expect(await api.setWindowAppearance("w-00", "local.demo", { background_color: null })).toEqual(
      running,
    );
    expect(await api.switchPluginMode("w-00", "local.demo", "dock")).toEqual(plugin);
    expect(await api.centerPluginWindow("w-00", "local.demo")).toEqual(running);
    expect(await api.setWindowDevtools("w-00", "local.demo", true)).toEqual(running);
    expect(calls[0]).toEqual({
      method: "plugin.running_list",
      params: { workspace_id: "w-00" },
    });
    expect(calls[1]).toEqual({
      method: "plugin.set_window_appearance",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.demo",
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.5,
        background_color: "#112233",
      },
    });
    expect(calls[2]).toEqual({
      method: "plugin.set_window_appearance",
      params: { workspace_id: "w-00", plugin_id: "local.demo", background_color: null },
    });
    expect(calls[3]).toEqual({
      method: "plugin.switch_mode",
      params: { workspace_id: "w-00", plugin_id: "local.demo", mode: "dock" },
    });
    expect(calls[4]).toEqual({
      method: "plugin.center_window",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[5]).toEqual({
      method: "plugin.set_window_devtools",
      params: { workspace_id: "w-00", plugin_id: "local.demo", open: true },
    });
  });
});
