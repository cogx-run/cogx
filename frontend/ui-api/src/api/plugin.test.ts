// 插件域单元测试：校验清单、详情、配置、导入与运行实例窗口的方法名、参数与解包。

import { describe, expect, test } from "bun:test";
import type { ImportCandidateView } from "@cogx/shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@cogx/shared/types/ImportOutcomeView";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import { createHostApi } from "@cogx/ui-api/host";
import { createFakeTransport } from "@cogx/ui-api/test-support";

// 构造插件资源测试数据。
function buildPluginView(): PluginView {
  return {
    plugin_id: "local.demo",
    source: "local",
    plugin_name: "demo",
    installed: true,
    domain: "demo.local.w-00.localhost",
    icon_path: null,
    meta: null,
    record: null,
  };
}

// 构造运行中插件视图测试数据。
function buildRunningPluginView(): RunningPluginView {
  return {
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
}

describe("plugin 域", () => {
  // 覆盖：插件列表、详情、偏好设置、配置、删除、开关、克隆与源码目录。
  test("插件方法参数与返回值", async () => {
    const plugin = buildPluginView();
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.list") {
        return { plugins: [plugin] };
      }
      if (method === "plugin.detail") {
        return { plugin, readme: null };
      }
      if (method === "plugin.config.get") {
        return { config: { value: 1 } };
      }
      if (method === "plugin.config.set") {
        return { config: { value: 2 } };
      }
      if (method === "plugin.delete") {
        return { removed: true };
      }
      if (method === "plugin.open" || method === "plugin.close") {
        return { ok: true };
      }
      return { plugin };
    });
    const api = createHostApi(transport);
    expect(await api.plugin.list("w-00")).toEqual([plugin]);
    expect(await api.plugin.detail("w-00", "local.demo")).toEqual({ plugin, readme: null });
    expect(await api.plugin.set("w-00", "local.demo", { favorited: true })).toEqual(plugin);
    expect(await api.plugin.set("w-00", "local.demo", { enabled: false })).toEqual(plugin);
    expect(await api.plugin.set("w-00", "local.demo", { auto_reload: true })).toEqual(plugin);
    expect(await api.plugin.set("w-00", "local.demo", { navbar: true })).toEqual(plugin);
    expect(await api.plugin.set("w-00", "local.demo", { open_with_workspace: true })).toEqual(
      plugin,
    );
    expect(await api.plugin.set("w-00", "local.demo", { default_mode: "solo" })).toEqual(plugin);
    expect(await api.plugin.set("w-00", "local.demo", { default_mode: null })).toEqual(plugin);
    expect(await api.plugin.config.get("w-00", "local.demo")).toEqual({ value: 1 });
    expect(await api.plugin.config.set("w-00", "local.demo", { value: 2 })).toEqual({ value: 2 });
    expect(await api.plugin.delete("w-00", "local.demo")).toBe(true);
    await api.plugin.open("w-00", "local.demo");
    await api.plugin.close("w-00", "local.demo");
    expect(await api.plugin.clone("w-00", "local.demo")).toEqual(plugin);
    expect(await api.plugin.clone("w-00", "local.demo", true)).toEqual(plugin);
    await api.plugin.openSourceDir("w-00", "local.demo");
    expect(await api.plugin.set("w-00", "local.demo", { clear_default_mode: true })).toEqual(
      plugin,
    );
    expect(calls[0]).toEqual({ method: "plugin.list", params: { workspace_id: "w-00" } });
    expect(calls[1]).toEqual({
      method: "plugin.detail",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[2]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", favorited: true },
    });
    expect(calls[3]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", enabled: false },
    });
    expect(calls[4]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", auto_reload: true },
    });
    expect(calls[5]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", navbar: true },
    });
    expect(calls[6]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", open_with_workspace: true },
    });
    expect(calls[7]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", default_mode: "solo" },
    });
    expect(calls[8]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", clear_default_mode: true },
    });
    expect(calls[9]).toEqual({
      method: "plugin.config.get",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[10]).toEqual({
      method: "plugin.config.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", config: { value: 2 } },
    });
    expect(calls[11]).toEqual({
      method: "plugin.delete",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[12]).toEqual({
      method: "plugin.open",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[13]).toEqual({
      method: "plugin.close",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[14]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: false },
    });
    expect(calls[15]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: true },
    });
    expect(calls[16]).toEqual({
      method: "plugin.open_source_dir",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[17]).toEqual({
      method: "plugin.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", clear_default_mode: true },
    });
  });

  // 覆盖：运行中插件列表、外观局部更新、形态切换、居中与调试开关。
  test("运行实例窗口方法参数与返回值", async () => {
    const running = buildRunningPluginView();
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.runtime.list") {
        return { instances: [running] };
      }
      if (method === "plugin.runtime.window.switch_mode") {
        return { ok: true };
      }
      return { instance: running };
    });
    const api = createHostApi(transport);
    expect(await api.plugin.runtime.list("w-00")).toEqual([running]);
    expect(
      await api.plugin.runtime.window.set("w-00", "local.demo", {
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.5,
        background_color: "#112233",
      }),
    ).toEqual(running);
    expect(
      await api.plugin.runtime.window.set("w-00", "local.demo", { background_color: null }),
    ).toEqual(running);
    await api.plugin.runtime.window.switchMode("w-00", "local.demo", "dock");
    expect(await api.plugin.runtime.window.center("w-00", "local.demo")).toEqual(running);
    expect(await api.plugin.runtime.window.devtools("w-00", "local.demo", true)).toEqual(running);
    expect(calls[0]).toEqual({
      method: "plugin.runtime.list",
      params: { workspace_id: "w-00" },
    });
    expect(calls[1]).toEqual({
      method: "plugin.runtime.window.set",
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
      method: "plugin.runtime.window.set",
      params: { workspace_id: "w-00", plugin_id: "local.demo", background_color: null },
    });
    expect(calls[3]).toEqual({
      method: "plugin.runtime.window.switch_mode",
      params: { workspace_id: "w-00", plugin_id: "local.demo", mode: "dock" },
    });
    expect(calls[4]).toEqual({
      method: "plugin.runtime.window.center",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[5]).toEqual({
      method: "plugin.runtime.window.devtools",
      params: { workspace_id: "w-00", plugin_id: "local.demo", open: true },
    });
  });

  // 覆盖：源码导入暂存、提交与剪贴板导入的方法名和参数。
  test("导入方法参数与返回值", async () => {
    const candidate: ImportCandidateView = {
      original_name: "我的工具",
      plugin_name: "wo-de-gong-ju",
    };
    const outcome: ImportOutcomeView = {
      staging_id: "sid",
      source_name: "bundle.zip",
      ok: true,
      error_code: null,
      error_message: null,
      plugins: [
        {
          original_name: "我的工具",
          plugin_id: "local.wo-de-gong-ju",
          source: "local",
          plugin_name: "wo-de-gong-ju",
        },
      ],
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.import.prepare") {
        return { staging_id: "sid", source_name: "bundle.zip", candidates: [candidate] };
      }
      if (method === "plugin.import.commit") {
        return { outcomes: [outcome] };
      }
      if (method === "plugin.import.clipboard") {
        return { outcome };
      }
      if (method === "plugin.import.from_paths") {
        return {
          outcomes: [
            {
              path: "/tmp/a.zip",
              ok: true,
              staging_id: "s1",
              error_code: null,
              error_message: null,
            },
            {
              path: "/tmp/b.html",
              ok: false,
              staging_id: null,
              error_code: "INVALID_ARGUMENT",
              error_message: "boom",
            },
          ],
        };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.plugin.import.prepare("sid")).toEqual({
      staging_id: "sid",
      source_name: "bundle.zip",
      candidates: [candidate],
    });
    expect(await api.plugin.import.fromPaths(["/tmp/a.zip", "/tmp/b.html"])).toEqual([
      {
        path: "/tmp/a.zip",
        ok: true,
        staging_id: "s1",
        error_code: null,
        error_message: null,
      },
      {
        path: "/tmp/b.html",
        ok: false,
        staging_id: null,
        error_code: "INVALID_ARGUMENT",
        error_message: "boom",
      },
    ]);
    expect(await api.plugin.import.commit("w-00", ["sid"])).toEqual([outcome]);
    expect(await api.plugin.import.clipboard("w-00", "<html></html>")).toEqual(outcome);
    expect(await api.plugin.import.clipboard("w-00", "<html></html>", "Name")).toEqual(outcome);
    expect(calls).toEqual([
      { method: "plugin.import.prepare", params: { staging_id: "sid" } },
      { method: "plugin.import.from_paths", params: { paths: ["/tmp/a.zip", "/tmp/b.html"] } },
      { method: "plugin.import.commit", params: { workspace_id: "w-00", staging_ids: ["sid"] } },
      {
        method: "plugin.import.clipboard",
        params: { workspace_id: "w-00", html: "<html></html>" },
      },
      {
        method: "plugin.import.clipboard",
        params: { workspace_id: "w-00", html: "<html></html>", name: "Name" },
      },
    ]);
  });
});
