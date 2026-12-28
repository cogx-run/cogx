// 宿主窗口控制 API：供宿主自绘标题栏与设置跳转调用，统一走 window.* 方法。

import type { ControlSettingsOpenParams } from "@cogx/shared/types/ControlSettingsOpenParams";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { WindowAlwaysOnTopParams } from "@cogx/shared/types/WindowAlwaysOnTopParams";
import type { WindowStartResizeDraggingParams } from "@cogx/shared/types/WindowStartResizeDraggingParams";
import type { WindowStateResult } from "@cogx/shared/types/WindowStateResult";
import type { HostTransport } from "../transport";

/// 宿主窗口控制 API。
export interface WindowApi {
  minimize(): Promise<OkResult>;
  toggle_maximize(): Promise<WindowStateResult>;
  close(): Promise<OkResult>;
  start_dragging(): Promise<OkResult>;
  start_resize_dragging(params: WindowStartResizeDraggingParams): Promise<OkResult>;
  set_always_on_top(params: WindowAlwaysOnTopParams): Promise<OkResult>;
  state(): Promise<WindowStateResult>;
  open_control_settings(params: ControlSettingsOpenParams): Promise<OkResult>;
}

// 创建窗口控制客户端：方法名与 HOST_METHODS 一一对应。
export function createWindowApi(transport: HostTransport): WindowApi {
  return {
    minimize: () => transport.request<OkResult>("window.minimize", {}),
    toggle_maximize: () => transport.request<WindowStateResult>("window.toggle_maximize", {}),
    close: () => transport.request<OkResult>("window.close", {}),
    start_dragging: () => transport.request<OkResult>("window.start_dragging", {}),
    start_resize_dragging: (params: WindowStartResizeDraggingParams) =>
      transport.request<OkResult>("window.start_resize_dragging", params),
    set_always_on_top: (params: WindowAlwaysOnTopParams) =>
      transport.request<OkResult>("window.set_always_on_top", params),
    state: () => transport.request<WindowStateResult>("window.state", {}),
    open_control_settings: (params: ControlSettingsOpenParams) =>
      transport.request<OkResult>("window.open_control_settings", params),
  };
}
