// 壁纸镜像域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { WallpaperListParams } from "@cogx/shared/types/WallpaperListParams";
import type { WallpaperListResult } from "@cogx/shared/types/WallpaperListResult";
import type { WallpaperSetParams } from "@cogx/shared/types/WallpaperSetParams";
import type { WallpaperTargetParams } from "@cogx/shared/types/WallpaperTargetParams";
import type { HostTransport } from "../transport";

/// 壁纸镜像域 API：列出显示器、保存配置与独立启停，全部返回最新显示器视图。
export interface WallpaperApi {
  list(params: WallpaperListParams): Promise<WallpaperListResult>;
  set(params: WallpaperSetParams): Promise<WallpaperListResult>;
  start(params: WallpaperTargetParams): Promise<WallpaperListResult>;
  stop(params: WallpaperTargetParams): Promise<WallpaperListResult>;
}

// 创建壁纸镜像域客户端：每个方法直接转发同名 wire 方法。
export function createWallpaperApi(transport: HostTransport): WallpaperApi {
  return {
    list: (params: WallpaperListParams) =>
      transport.request<WallpaperListResult>("wallpaper.list", params),
    set: (params: WallpaperSetParams) =>
      transport.request<WallpaperListResult>("wallpaper.set", params),
    start: (params: WallpaperTargetParams) =>
      transport.request<WallpaperListResult>("wallpaper.start", params),
    stop: (params: WallpaperTargetParams) =>
      transport.request<WallpaperListResult>("wallpaper.stop", params),
  };
}
