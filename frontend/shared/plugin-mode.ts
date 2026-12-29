// 插件运行形态纯辅助：运行时取值列表与类型守卫，供引导解析与插件前端共用。

import type { PluginMode } from "./types/PluginMode";

/// 与 Rust 契约 `PluginMode` 保持一致的全部运行形态。
export const PLUGIN_MODES = ["dock", "solo", "wallpaper"] as const satisfies readonly PluginMode[];

// 判定任意值是否为合法的插件运行形态。
export function isPluginMode(value: unknown): value is PluginMode {
  for (const mode of PLUGIN_MODES) {
    if (value === mode) {
      return true;
    }
  }
  return false;
}
