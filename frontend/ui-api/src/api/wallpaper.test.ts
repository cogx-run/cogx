// 壁纸模式域单元测试：校验各方法 wire 方法名、snake_case 入参与槽位列表返回。

import { describe, expect, test } from "bun:test";
import type { WallpaperSlotView } from "@cogx/shared/types/WallpaperSlotView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("wallpaper 域", () => {
  // 覆盖：列表、保存目标、启动、停止与轮转启动均透传参数并原样返回槽位视图。
  test("壁纸模式方法参数与返回值", async () => {
    const slot: WallpaperSlotView = {
      index: 1,
      display_id: "display1",
      name: "DISPLAY1",
      primary: true,
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
      scale_factor: 1,
      target: {
        workspace_id: "w-00",
        kind: "plugin",
        target_id: "local.clock",
      },
      workspace_name: "demo",
      target_title: "时钟",
      running: true,
    };
    const { transport, calls } = createFakeTransport(() => ({ slots: [slot] }));
    const api = createHostApi(transport);
    expect(await api.wallpaper.list()).toEqual({ slots: [slot] });
    expect(
      await api.wallpaper.set({
        display_id: "display1",
        target: { workspace_id: "w-00", kind: "plugin", target_id: "local.clock" },
      }),
    ).toEqual({ slots: [slot] });
    expect(await api.wallpaper.start({ display_id: "display1" })).toEqual({ slots: [slot] });
    expect(await api.wallpaper.stop({ display_id: "display1" })).toEqual({ slots: [slot] });
    expect(
      await api.wallpaper.start_target({
        workspace_id: "w-00",
        kind: "preset",
        target_id: "p-00",
      }),
    ).toEqual({ slots: [slot] });
    expect(calls).toEqual([
      { method: "wallpaper.list", params: {} },
      {
        method: "wallpaper.set",
        params: {
          display_id: "display1",
          target: { workspace_id: "w-00", kind: "plugin", target_id: "local.clock" },
        },
      },
      { method: "wallpaper.start", params: { display_id: "display1" } },
      { method: "wallpaper.stop", params: { display_id: "display1" } },
      {
        method: "wallpaper.start_target",
        params: { workspace_id: "w-00", kind: "preset", target_id: "p-00" },
      },
    ]);
  });
});
