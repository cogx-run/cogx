// 壁纸镜像域单元测试：校验四个方法的 wire 方法名、snake_case 入参与最新显示器列表返回。

import { describe, expect, test } from "bun:test";
import type { WallpaperDisplayView } from "@cogx/shared/types/WallpaperDisplayView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("wallpaper 域", () => {
  // 覆盖：列表、保存、启动与停止均透传参数并原样返回显示器视图。
  test("壁纸镜像方法参数与返回值", async () => {
    const display: WallpaperDisplayView = {
      display_id: "display1-1920x1080",
      name: "DISPLAY1",
      primary: true,
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
      scale_factor: 1,
      plugin_id: "local.clock",
      scale_percent: 100,
      running: true,
      running_plugin_id: "local.clock",
      owner_workspace_id: "w-00",
      owner_workspace_name: "demo",
    };
    const { transport, calls } = createFakeTransport(() => ({ displays: [display] }));
    const api = createHostApi(transport);
    const workspaceId = "w-00";
    const displayId = "display1-1920x1080";
    expect(await api.wallpaper.list({ workspace_id: workspaceId })).toEqual({
      displays: [display],
    });
    expect(
      await api.wallpaper.set({
        workspace_id: workspaceId,
        display_id: displayId,
        plugin_id: "local.clock",
        scale_percent: 125,
      }),
    ).toEqual({ displays: [display] });
    expect(await api.wallpaper.start({ workspace_id: workspaceId, display_id: displayId })).toEqual(
      { displays: [display] },
    );
    expect(await api.wallpaper.stop({ workspace_id: workspaceId, display_id: displayId })).toEqual({
      displays: [display],
    });
    expect(calls).toEqual([
      { method: "wallpaper.list", params: { workspace_id: workspaceId } },
      {
        method: "wallpaper.set",
        params: {
          workspace_id: workspaceId,
          display_id: displayId,
          plugin_id: "local.clock",
          scale_percent: 125,
        },
      },
      { method: "wallpaper.start", params: { workspace_id: workspaceId, display_id: displayId } },
      { method: "wallpaper.stop", params: { workspace_id: workspaceId, display_id: displayId } },
    ]);
  });
});
