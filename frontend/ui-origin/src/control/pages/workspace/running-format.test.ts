// 运行中插件格式化辅助单元测试：形态/状态文案、时长与外观补丁合并。

import { describe, expect, test } from "bun:test";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import {
  formatDuration,
  modeText,
  stateText,
  withWindowPatch,
} from "@src/control/pages/workspace/running-format";

// 构造运行中插件视图测试数据。
function buildRunning(): RunningPluginView {
  return {
    plugin_id: "local.demo",
    title: "Demo",
    mode: "solo",
    is_weblet: false,
    state: "ready",
    started_at: 1000,
    launch_id: 1,
    preset_id: null,
    solo_window: {
      x: 0,
      y: 0,
      width: 360,
      height: 480,
      always_on_top: false,
      click_through: false,
      titlebar: true,
      transparent: false,
      show_in_taskbar: false,
    },
    transparent_allowed: true,
    devtools_open: false,
    memory_bytes: null,
    token_ready: true,
    api_ready: true,
    page_ready: true,
  };
}

describe("running-format", () => {
  // 覆盖：形态与状态文案映射，未知状态保留原值。
  test("形态与状态文案", () => {
    const t = (key: string) => key;
    expect(modeText(buildRunning(), t)).toBe("workspaceRunning.modeSolo");
    expect(modeText({ ...buildRunning(), is_weblet: true }, t)).toBe("workspaceRunning.modeWeblet");
    expect(modeText({ ...buildRunning(), mode: "dock" }, t)).toBe("workspaceRunning.modeDock");
    expect(stateText("ready", t)).toBe("workspaceRunning.stateReady");
    expect(stateText("loading", t)).toBe("workspaceRunning.stateLoading");
    expect(stateText("unknown", t)).toBe("unknown");
  });

  // 覆盖：时长格式化与外观补丁合并，标题栏与透明开关写入本地快照。
  test("时长与外观补丁", () => {
    const t = (key: string) => key;
    expect(formatDuration(null, 1000, t)).toBe("—");
    expect(formatDuration(1000, 61000, t)).toBe("workspaceRunning.durationMinutes");
    const updated = withWindowPatch(buildRunning(), {
      always_on_top: true,
      click_through: true,
      titlebar: false,
      transparent: true,
      show_in_taskbar: true,
    });
    expect(updated.solo_window).toMatchObject({
      always_on_top: true,
      click_through: true,
      titlebar: false,
      transparent: true,
      show_in_taskbar: true,
    });
  });
});
