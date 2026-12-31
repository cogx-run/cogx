// 插件坞文案辅助：运行模式菜单文案与分类标签文案，主窗侧栏、独立窗口与右键菜单共用。

import type { DockConfig } from "@cogx/shared/types/DockConfig";
import { t } from "@src/i18n";

/// 插件坞支持的运行模式。
export type DockRunMode = "dock" | "solo" | "wallpaper";

/// 按运行状态取运行模式菜单文案：已运行显示“重启”，未运行显示“启动”。
export function dockRunModeLabel(running: boolean, mode: DockRunMode): string {
  if (running) {
    if (mode === "dock") {
      return t("dockMenu.runDockRestart");
    }
    if (mode === "solo") {
      return t("dockMenu.runSoloRestart");
    }
    return t("dockMenu.runWallpaperRestart");
  }
  if (mode === "dock") {
    return t("dockMenu.runDock");
  }
  if (mode === "solo") {
    return t("dockMenu.runSolo");
  }
  return t("dockMenu.runWallpaper");
}

/// 分类标签文案：默认分类走翻译，自定义分类取用户填写的名称，缺失时回退分类标识。
export function dockCategoryLabel(dock: DockConfig, categoryId: string): string {
  switch (categoryId) {
    case "plugin":
      return t("dockUi.categoryPlugin");
    case "weblet":
      return t("dockUi.categoryWeblet");
    case "preset":
      return t("dockUi.categoryPreset");
    case "launcher":
      return t("dockUi.categoryLauncher");
    default: {
      const found = dock.categories.find((category) => category.category_id === categoryId);
      return found?.name ?? categoryId;
    }
  }
}
