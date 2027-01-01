// 运行中插件页的纯格式化辅助：运行形态、状态与时长文案映射。

import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";

/// 组件传入的翻译函数签名：只需要按 key 与命名参数取文案。
export type RunningTranslate = (key: string, named?: Record<string, unknown>) => string;

// 运行形态文案：Solo/Weblet 与 Dock 区分展示。
export function modeText(plugin: RunningPluginView, t: RunningTranslate): string {
  if (plugin.mode === "solo") {
    return plugin.is_weblet ? t("workspaceRunning.modeWeblet") : t("workspaceRunning.modeSolo");
  }
  if (plugin.mode === "wallpaper") {
    return t("workspaceRunning.modeWallpaper");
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
