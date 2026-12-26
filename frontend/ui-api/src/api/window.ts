// 宿主窗口控制 API：供宿主自绘标题栏调用，统一走 window.* 方法。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { WindowStateResult } from "@cogx/shared/types/WindowStateResult";
import type { HostTransport } from "../transport";

/// 宿主窗口控制 API。
export interface WindowApi {
  minimize(): Promise<OkResult>;
  toggle_maximize(): Promise<WindowStateResult>;
  close(): Promise<OkResult>;
  start_dragging(): Promise<OkResult>;
  state(): Promise<WindowStateResult>;
}

// 创建窗口控制客户端：方法名与 HOST_METHODS 一一对应。
export function createWindowApi(transport: HostTransport): WindowApi {
  return {
    minimize: () => transport.request<OkResult>("window.minimize", {}),
    toggle_maximize: () => transport.request<WindowStateResult>("window.toggle_maximize", {}),
    close: () => transport.request<OkResult>("window.close", {}),
    start_dragging: () => transport.request<OkResult>("window.start_dragging", {}),
    state: () => transport.request<WindowStateResult>("window.state", {}),
  };
}
