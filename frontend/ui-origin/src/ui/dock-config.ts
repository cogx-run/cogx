// 前端占位用的空插件坞配置：宿主 `dock.get` 返回的默认值才是唯一来源，这里只保证结构完整。

import type { DockConfig } from "@cogx/shared/types/DockConfig";

/// 构造未从宿主拿到配置前的占位插件坞配置；`detached` 对应独立插件坞窗口。
export function emptyDockConfig(detached = false): DockConfig {
  return {
    detached,
    edge: "left",
    items: [],
    hidden: [],
    transparent: false,
    titlebar: false,
    categories: [],
    category_order: ["plugin", "weblet", "preset", "launcher"],
    assignments: [],
  };
}
