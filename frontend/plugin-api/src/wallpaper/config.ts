// 壁纸镜像同步配置：从宿主注入的引导与壁纸配置脚本读取令牌、角色、缩放与同步地址。

import { readJsonScriptObject } from "@cogx/shared/bootstrap";

/// 同步角色：普通插件页作为事件源，壁纸镜像页作为接收端。
export type SyncRole = "source" | "wallpaper";

/// 本页的壁纸同步配置。
export interface WallpaperSyncConfig {
  role: SyncRole;
  scale: number;
  token: string;
  syncUrl: string;
}

// 解析角色字段；未知值返回 null。
function parseRole(value: unknown): SyncRole | null {
  if (value === "source" || value === "wallpaper") {
    return value;
  }
  return null;
}

// 读取当前页面配置；令牌缺失、配置脚本缺失或字段非法时返回 null。
export function readWallpaperSyncConfig(): WallpaperSyncConfig | null {
  const bootstrap = readJsonScriptObject("cogx-bootstrap");
  const config = readJsonScriptObject("cogx-wallpaper-config");
  if (bootstrap === null || config === null) {
    return null;
  }
  const token = bootstrap["token"];
  const syncUrl = config["sync_url"];
  const role = parseRole(config["role"]);
  if (typeof token !== "string" || token.length === 0) {
    return null;
  }
  if (typeof syncUrl !== "string" || syncUrl.length === 0 || role === null) {
    return null;
  }
  const rawScale = config["scale"];
  const scale =
    typeof rawScale === "number" && Number.isFinite(rawScale) && rawScale > 0 ? rawScale : 100;
  return { role, scale, token, syncUrl };
}
