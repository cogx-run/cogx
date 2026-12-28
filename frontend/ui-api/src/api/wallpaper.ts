// 壁纸模式域宿主 API：全局显示器槽位、目标保存、指定显示器启停与快捷轮转启动。

import type { WallpaperDisplayParams } from "@cogx/shared/types/WallpaperDisplayParams";
import type { WallpaperListParams } from "@cogx/shared/types/WallpaperListParams";
import type { WallpaperListResult } from "@cogx/shared/types/WallpaperListResult";
import type { WallpaperSetParams } from "@cogx/shared/types/WallpaperSetParams";
import type { WallpaperStartTargetParams } from "@cogx/shared/types/WallpaperStartTargetParams";
import type { HostTransport } from "../transport";

/// 壁纸模式域 API：槽位列表、目标保存、指定显示器启停与按序号轮转启动。
export interface WallpaperApi {
  list(params?: WallpaperListParams): Promise<WallpaperListResult>;
  set(params: WallpaperSetParams): Promise<WallpaperListResult>;
  start(params: WallpaperDisplayParams): Promise<WallpaperListResult>;
  stop(params: WallpaperDisplayParams): Promise<WallpaperListResult>;
  start_target(params: WallpaperStartTargetParams): Promise<WallpaperListResult>;
}

// 创建壁纸模式域客户端：每个方法直接转发同名 wire 方法。
export function createWallpaperApi(transport: HostTransport): WallpaperApi {
  return {
    list: (params: WallpaperListParams = {}) =>
      transport.request<WallpaperListResult>("wallpaper.list", params),
    set: (params: WallpaperSetParams) =>
      transport.request<WallpaperListResult>("wallpaper.set", params),
    start: (params: WallpaperDisplayParams) =>
      transport.request<WallpaperListResult>("wallpaper.start", params),
    stop: (params: WallpaperDisplayParams) =>
      transport.request<WallpaperListResult>("wallpaper.stop", params),
    start_target: (params: WallpaperStartTargetParams) =>
      transport.request<WallpaperListResult>("wallpaper.start_target", params),
  };
}
