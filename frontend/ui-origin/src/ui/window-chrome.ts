// 宿主窗口外壳共用能力：平台粗判、窗口状态读取与窗口控制动作。

import type { HostClient } from "@cogx/ui-api";

/// 窗口状态快照：平台标识与是否最大化。
export interface WindowStateSnapshot {
  platform: string;
  maximized: boolean;
}

// 初始平台提示：在 window.state() 返回前先按 UA 粗判，避免 macOS 标题栏短暂盖到红绿灯下方。
export function detectInitialPlatform(): string {
  if (typeof navigator === "undefined") {
    return "";
  }
  const userAgent = navigator.userAgent;
  if (userAgent.includes("Macintosh") || userAgent.includes("Mac OS X")) {
    return "macos";
  }
  if (userAgent.includes("Windows")) {
    return "windows";
  }
  if (userAgent.includes("Linux")) {
    return "linux";
  }
  return "";
}

// 把平台标识同步到 html[data-platform]，供窗口外壳边框样式使用。
export function applyPlatformAttribute(platform: string): void {
  if (platform.length > 0 && typeof document !== "undefined") {
    document.documentElement.dataset.platform = platform;
  }
}

// 读取窗口状态；失败返回 null，不阻塞页面。
export async function fetchWindowState(client: HostClient): Promise<WindowStateSnapshot | null> {
  try {
    const state = await client.api.window.state();
    return { platform: state.platform, maximized: state.maximized };
  } catch {
    return null;
  }
}

// 判断事件目标是否属于交互控件；交互控件不触发窗口拖动与双击最大化。
export function isInteractiveTarget(event: MouseEvent): boolean {
  const target = event.target as HTMLElement | null;
  if (target === null) {
    return false;
  }
  return target.closest("button, [data-no-drag]") !== null;
}

// 开始拖动当前宿主窗口。
export async function startWindowDragging(client: HostClient): Promise<void> {
  try {
    await client.api.window.start_dragging();
  } catch {
    // 拖动失败忽略，不影响页面操作。
  }
}

// 最小化当前宿主窗口。
export async function minimizeWindow(client: HostClient): Promise<void> {
  try {
    await client.api.window.minimize();
  } catch {
    // 最小化失败忽略。
  }
}

// 切换最大化并返回最新状态；失败返回 null。
export async function toggleWindowMaximize(client: HostClient): Promise<boolean | null> {
  try {
    const state = await client.api.window.toggle_maximize();
    return state.maximized;
  } catch {
    return null;
  }
}

// 关闭当前宿主窗口。
export async function closeWindow(client: HostClient): Promise<void> {
  try {
    await client.api.window.close();
  } catch {
    // 关闭失败忽略。
  }
}
