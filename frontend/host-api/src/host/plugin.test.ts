// 宿主 API 客户端单元测试：校验参数映射与返回值解包。

import { describe, expect, test } from "bun:test";
import type { PluginView } from "@shared/types/PluginView";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import { createHostApi } from "@host-api/host";
import { createFakeTransport } from "@host-api/host/test-support";

describe("createHostApi", () => {
  // 覆盖：插件列表、合并更新、配置、说明书、删除与打开关闭的参数和返回值。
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
      if (method === "plugin.config.get") {
        return { config: { value: 1 }, schema: {} };
      }
      if (method === "plugin.config.set") {
        return { config: { value: 2 } };
      }
      if (method === "plugin.readme") {
        return { readme: null };
      }
      if (method === "plugin.delete") {
        return { removed: true };
      }
      if (method === "plugin.clear_site_data") {
        return { cleared: true };
      }
      return { plugin };
    });
    const api = createHostApi(transport);
    expect(await api.pluginList("w-00")).toEqual([plugin]);
    expect(await api.pluginUpdate("w-00", "local.demo", { favorited: true })).toEqual(plugin);
    expect(await api.pluginUpdate("w-00", "local.demo", { enabled: false })).toEqual(plugin);
    expect(await api.pluginUpdate("w-00", "local.demo", { auto_reload: true })).toEqual(plugin);
    expect(await api.pluginUpdate("w-00", "local.demo", { navbar: true })).toEqual(plugin);
    expect(await api.pluginUpdate("w-00", "local.demo", { open_with_workspace: true })).toEqual(
      plugin,
    );
    expect(await api.pluginUpdate("w-00", "local.demo", { default_mode: "solo" })).toEqual(plugin);
    expect(await api.pluginUpdate("w-00", "local.demo", { default_mode: null })).toEqual(plugin);
    expect(await api.pluginConfigGet("w-00", "local.demo")).toEqual({
      config: { value: 1 },
      schema: {},
    });
    expect(await api.pluginConfigSet("w-00", "local.demo", { value: 2 })).toEqual({ value: 2 });
    expect(await api.pluginReadme("w-00", "local.demo")).toBeNull();
    expect(await api.pluginDelete("w-00", "local.demo")).toBe(true);
    expect(await api.pluginClearSiteData("w-00", "local.demo")).toBe(true);
    expect(await api.pluginOpen("w-00", "local.demo")).toEqual(plugin);
    expect(await api.pluginClose("w-00", "local.demo")).toEqual(plugin);
    expect(await api.pluginClone("w-00", "local.demo")).toEqual(plugin);
    expect(await api.pluginClone("w-00", "local.demo", true)).toEqual(plugin);
    expect(calls[0]).toEqual({ method: "plugin.list", params: { workspace_id: "w-00" } });
    expect(calls[1]).toEqual({
      method: "plugin.update",
      params: { workspace_id: "w-00", plugin_id: "local.demo", patch: { favorited: true } },
    });
    expect(calls[2]).toEqual({
      method: "plugin.update",
      params: { workspace_id: "w-00", plugin_id: "local.demo", patch: { enabled: false } },
    });
    expect(calls[3]).toEqual({
      method: "plugin.update",
      params: { workspace_id: "w-00", plugin_id: "local.demo", patch: { auto_reload: true } },
    });
    expect(calls[4]).toEqual({
      method: "plugin.update",
      params: { workspace_id: "w-00", plugin_id: "local.demo", patch: { navbar: true } },
    });
    expect(calls[5]).toEqual({
      method: "plugin.update",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.demo",
        patch: { open_with_workspace: true },
      },
    });
    expect(calls[6]).toEqual({
      method: "plugin.update",
      params: { workspace_id: "w-00", plugin_id: "local.demo", patch: { default_mode: "solo" } },
    });
    expect(calls[7]).toEqual({
      method: "plugin.update",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.demo",
        patch: { clear_default_mode: true },
      },
    });
    expect(calls[8]).toEqual({
      method: "plugin.config.get",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[9]).toEqual({
      method: "plugin.config.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", config: { value: 2 } },
    });
    expect(calls[10]).toEqual({
      method: "plugin.readme",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[11]).toEqual({
      method: "plugin.delete",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[12]).toEqual({
      method: "plugin.clear_site_data",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[13]).toEqual({
      method: "plugin.open",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[14]).toEqual({
      method: "plugin.close",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[15]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: false },
    });
    expect(calls[16]).toEqual({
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
      if (method === "plugin.window.switch_mode") {
        return { plugin };
      }
      return { plugin: running };
    });
    const api = createHostApi(transport);
    expect(await api.pluginRunningList("w-00")).toEqual([running]);
    expect(
      await api.pluginWindowUpdate("w-00", "local.demo", {
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.5,
        background_color: "#112233",
      }),
    ).toEqual(running);
    expect(await api.pluginWindowUpdate("w-00", "local.demo", { background_color: null })).toEqual(
      running,
    );
    expect(await api.pluginWindowSwitchMode("w-00", "local.demo", "dock")).toEqual(plugin);
    expect(await api.pluginWindowCenter("w-00", "local.demo")).toEqual(running);
    expect(await api.pluginWindowDevtools("w-00", "local.demo", true)).toEqual(running);
    expect(calls[0]).toEqual({
      method: "plugin.running_list",
      params: { workspace_id: "w-00" },
    });
    expect(calls[1]).toEqual({
      method: "plugin.window.update",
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
      method: "plugin.window.update",
      params: { workspace_id: "w-00", plugin_id: "local.demo", background_color: null },
    });
    expect(calls[3]).toEqual({
      method: "plugin.window.switch_mode",
      params: { workspace_id: "w-00", plugin_id: "local.demo", mode: "dock" },
    });
    expect(calls[4]).toEqual({
      method: "plugin.window.center",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[5]).toEqual({
      method: "plugin.window.devtools",
      params: { workspace_id: "w-00", plugin_id: "local.demo", open: true },
    });
  });
});
