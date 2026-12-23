// 分屏预设与程序坞域单元测试：校验入参映射与结果解包。

import { describe, expect, test } from "bun:test";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { createHostApi } from "@cogx/host-api/host";
import { createFakeTransport } from "@cogx/host-api/test-support";

describe("preset 与 dock 域", () => {
  // 覆盖：分屏预设与程序坞方法的入参与结果解包。
  test("分屏预设与程序坞方法参数与返回值", async () => {
    const preset: PresetView = {
      preset_id: "p-00",
      name: "办公",
      mode: "dock",
      layout: "two",
      panel_slots: ["local.demo", null],
      solo_slots: [],
      running: false,
      running_place: null,
    };
    const input: PresetInput = {
      preset_id: null,
      name: "办公",
      mode: "dock",
      layout: "two",
      panel_slots: ["local.demo", null],
      solo_slots: [],
    };
    const dock: DockConfig = {
      detached: false,
      edge: "left",
      items: [{ kind: "plugin", id: "local.demo" }],
      hidden: [],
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
      running: false,
      running_mode: null,
      running_preset_id: null,
      state: null,
      domain: "demo.local.w-00.localhost",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "preset.list") {
        return { presets: [preset] };
      }
      if (method === "preset.delete") {
        return { removed: true };
      }
      if (method === "preset.reopen_slot") {
        return { plugin };
      }
      if (method === "dock.get" || method === "dock.save") {
        return { dock };
      }
      return { preset };
    });
    const api = createHostApi(transport);
    expect(await api.preset.list("w-00")).toEqual([preset]);
    expect(await api.preset.save("w-00", input)).toEqual(preset);
    expect(await api.preset.delete("w-00", "p-00")).toBe(true);
    expect(await api.preset.open("w-00", "p-00")).toEqual(preset);
    expect(await api.preset.reopenSlot("w-00", "p-00", "local.demo")).toEqual(plugin);
    expect(await api.dock.get("w-00")).toEqual(dock);
    expect(await api.dock.save("w-00", dock)).toEqual(dock);
    expect(calls[0]).toEqual({ method: "preset.list", params: { workspace_id: "w-00" } });
    expect(calls[1]).toEqual({
      method: "preset.save",
      params: { workspace_id: "w-00", preset: input },
    });
    expect(calls[2]).toEqual({
      method: "preset.delete",
      params: { workspace_id: "w-00", preset_id: "p-00" },
    });
    expect(calls[3]).toEqual({
      method: "preset.open",
      params: { workspace_id: "w-00", preset_id: "p-00" },
    });
    expect(calls[4]).toEqual({
      method: "preset.reopen_slot",
      params: { workspace_id: "w-00", preset_id: "p-00", plugin_id: "local.demo" },
    });
    expect(calls[5]).toEqual({ method: "dock.get", params: { workspace_id: "w-00" } });
    expect(calls[6]).toEqual({
      method: "dock.save",
      params: { workspace_id: "w-00", dock },
    });
  });
});
