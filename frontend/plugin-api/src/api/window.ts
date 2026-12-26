// 插件窗口控制 API：最小化、最大化、全屏、关闭与状态查询；仅一般插件 Solo 窗口可用。

import type { WindowApi, WindowState } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { WindowApi, WindowState };

// 解析宿主返回的窗口状态；字段类型不符时回落 false。
function parseWindowState(value: unknown): WindowState {
  if (typeof value !== "object" || value === null) {
    return { maximized: false, fullscreen: false };
  }
  const record = value as Record<string, unknown>;
  return {
    maximized: record["maximized"] === true,
    fullscreen: record["fullscreen"] === true,
  };
}

// 创建窗口控制 API；wire 字段保持 snake_case。
export function createWindowApi(transport: PluginTransport): WindowApi {
  return {
    minimize: async () => {
      await transport.request("window.minimize", {});
    },
    toggleMaximize: async () =>
      parseWindowState(await transport.request("window.toggle_maximize", {})),
    toggleFullscreen: async () =>
      parseWindowState(await transport.request("window.toggle_fullscreen", {})),
    close: async () => {
      await transport.request("window.close", {});
    },
    getState: async () => parseWindowState(await transport.request("window.state", {})),
  };
}
