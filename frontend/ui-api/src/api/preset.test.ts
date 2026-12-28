// 场景预设与插件坞域单元测试：校验对象参数与原始响应。

import { describe, expect, test } from "bun:test";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("preset 与 dock 域", () => {
  // 覆盖：场景预设与插件坞方法的对象参数和原始响应。
  test("场景预设与插件坞方法参数与返回值", async () => {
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
      transparent: true,
      titlebar: false,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "preset.list") {
        return { presets: [preset], page: 1, page_size: 30, total: 1, has_more: false };
      }
      if (method === "preset.delete") {
        return { removed: true };
      }
      if (method === "preset.reopen_slot") {
        return { ok: true };
      }
      if (method === "dock.get" || method === "dock.set") {
        return { dock };
      }
      return { preset };
    });
    const api = createHostApi(transport);
    expect(await api.preset.list({ workspace_id: "w-00" })).toEqual({
      presets: [preset],
      page: 1,
      page_size: 30,
      total: 1,
      has_more: false,
    });
    expect(await api.preset.detail({ workspace_id: "w-00", preset_id: "p-00" })).toEqual({
      preset,
    });
    expect(await api.preset.set({ workspace_id: "w-00", preset: input })).toEqual({ preset });
    expect(await api.preset.delete({ workspace_id: "w-00", preset_id: "p-00" })).toEqual({
      removed: true,
    });
    expect(await api.preset.open({ workspace_id: "w-00", preset_id: "p-00" })).toEqual({ preset });
    expect(await api.preset.close({ workspace_id: "w-00", preset_id: "p-00" })).toEqual({ preset });
    expect(
      await api.preset.reopen_slot({
        workspace_id: "w-00",
        preset_id: "p-00",
        plugin_id: "local.demo",
      }),
    ).toEqual({ ok: true });
    expect(await api.dock.get({ workspace_id: "w-00" })).toEqual({ dock });
    expect(await api.dock.set({ workspace_id: "w-00", dock })).toEqual({ dock });
    expect(calls).toEqual([
      { method: "preset.list", params: { workspace_id: "w-00" } },
      { method: "preset.detail", params: { workspace_id: "w-00", preset_id: "p-00" } },
      { method: "preset.set", params: { workspace_id: "w-00", preset: input } },
      { method: "preset.delete", params: { workspace_id: "w-00", preset_id: "p-00" } },
      { method: "preset.open", params: { workspace_id: "w-00", preset_id: "p-00" } },
      { method: "preset.close", params: { workspace_id: "w-00", preset_id: "p-00" } },
      {
        method: "preset.reopen_slot",
        params: { workspace_id: "w-00", preset_id: "p-00", plugin_id: "local.demo" },
      },
      { method: "dock.get", params: { workspace_id: "w-00" } },
      { method: "dock.set", params: { workspace_id: "w-00", dock } },
    ]);
  });
});
