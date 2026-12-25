// 运行中插件页的纯格式化与补丁合并辅助：文案映射、时长文本与本地外观补丁。

import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";

// 窗口外观局部补丁：字段与 Rust 参数结构一致，不含工作区与插件定位键。
export type WindowAppearancePatch = Omit<PluginWindowUpdateParams, "workspace_id" | "plugin_id">;

/// 组件传入的翻译函数签名：只需要按 key 与命名参数取文案。
export type RunningTranslate = (key: string, named?: Record<string, unknown>) => string;

// 运行形态文案：Solo/Weblet 与 Dock 区分展示。
export function modeText(plugin: RunningPluginView, t: RunningTranslate): string {
  if (plugin.mode === "solo") {
    return plugin.is_weblet ? t("workspaceRunning.modeWeblet") : t("workspaceRunning.modeSolo");
  }
  return t("workspaceRunning.modeDock");
}

// 实例状态文案：未知状态原样返回。
export function stateText(state: string, t: RunningTranslate): string {
  if (state === "ready") {
    return t("workspaceRunning.stateReady");
  }
  if (state === "loading") {
    return t("workspaceRunning.stateLoading");
  }
  return state;
}

// 窗口不透明度百分比：缺少窗口状态时按 100 展示。
export function opacityPercent(soloWindow: SoloWindowState | null): number {
  if (soloWindow === null) {
    return 100;
  }
  return Math.round(soloWindow.opacity * 100);
}

// 背景色展示文本：未设置时显示默认背景文案。
export function backgroundText(soloWindow: SoloWindowState | null, t: RunningTranslate): string {
  if (soloWindow === null || soloWindow.background_color === null) {
    return t("workspaceRunning.defaultBackground");
  }
  return soloWindow.background_color;
}

// 把运行时长格式化为当前语言的易读文本；缺少启动时间显示破折号。
export function formatDuration(startedAt: number | null, now: number, t: RunningTranslate): string {
  if (startedAt === null) {
    return "—";
  }
  const totalSeconds = Math.max(0, Math.floor((now - startedAt) / 1000));
  if (totalSeconds < 60) {
    return t("workspaceRunning.durationSeconds", { seconds: totalSeconds });
  }
  const totalMinutes = Math.floor(totalSeconds / 60);
  if (totalMinutes < 60) {
    return t("workspaceRunning.durationMinutes", {
      minutes: totalMinutes,
      seconds: totalSeconds % 60,
    });
  }
  const totalHours = Math.floor(totalMinutes / 60);
  if (totalHours < 24) {
    return t("workspaceRunning.durationHours", { hours: totalHours, minutes: totalMinutes % 60 });
  }
  const totalDays = Math.floor(totalHours / 24);
  return t("workspaceRunning.durationDays", { days: totalDays, hours: totalHours % 24 });
}

// 把待发送的外观补丁合入响应结果，避免拖动过程中旧响应把滑块值顶回去。
export function withWindowPatch(
  plugin: RunningPluginView,
  patch: WindowAppearancePatch,
): RunningPluginView {
  if (plugin.solo_window === null) {
    return plugin;
  }
  const solo: SoloWindowState = { ...plugin.solo_window };
  if (patch.always_on_top !== undefined) {
    solo.always_on_top = patch.always_on_top;
  }
  if (patch.click_through !== undefined) {
    solo.click_through = patch.click_through;
  }
  if (patch.frame !== undefined) {
    solo.frame = patch.frame;
  }
  if (patch.opacity !== undefined) {
    solo.opacity = patch.opacity;
  }
  if (patch.background_color !== undefined) {
    solo.background_color =
      patch.background_color === null ? null : patch.background_color.toUpperCase();
  }
  return {
    ...plugin,
    solo_window: solo,
  };
}
