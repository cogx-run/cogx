// 控制中心侧栏导航模型：按域分组并把 Phosphor 图标绑定到菜单项。

import type { Component } from "vue";
import {
  PhAppWindow,
  PhArchive,
  PhArrowSquareIn,
  PhColumns,
  PhDatabase,
  PhFolderPlus,
  PhFolders,
  PhGlobe,
  PhHardDrives,
  PhPackage,
  PhPaintBrush,
  PhPalette,
  PhPower,
  PhPuzzlePiece,
  PhScroll,
  PhSignOut,
  PhSlidersHorizontal,
  PhSquaresFour,
  PhTranslate,
  PhTrash,
  PhWrench,
} from "@phosphor-icons/vue";
import type { DomainKey } from "@src/control/store";

/// 侧栏菜单项：菜单标识、文案键与图标组件。
export interface NavItem {
  id: string;
  labelKey: string;
  icon: Component;
}

/// 侧栏分组：分组标识、分组标题键与组内菜单。
export interface NavGroup {
  id: string;
  labelKey: string;
  items: NavItem[];
}

// 取指定域菜单的翻译键；未登记返回占位页标题键。
export function navLabelKey(domain: DomainKey, menu: string): string {
  for (const group of CONTROL_NAV[domain]) {
    for (const item of group.items) {
      if (item.id === menu) {
        return item.labelKey;
      }
    }
  }
  return "shell.placeholderTitle";
}

/// 三个域的侧栏分组配置；同一侧栏内图标互不重复。
export const CONTROL_NAV: Record<DomainKey, NavGroup[]> = {
  global: [
    {
      id: "workspace",
      labelKey: "menuGroup.workspace",
      items: [{ id: "workspaces", labelKey: "menu.workspaces", icon: PhFolders }],
    },
    {
      id: "system",
      labelKey: "menuGroup.system",
      items: [
        { id: "appearance", labelKey: "menu.appearance", icon: PhPalette },
        { id: "system", labelKey: "menu.system", icon: PhWrench },
        { id: "language", labelKey: "menu.language", icon: PhTranslate },
        { id: "logs", labelKey: "menu.logs", icon: PhScroll },
        { id: "backups", labelKey: "menu.backups", icon: PhArchive },
        { id: "cache", labelKey: "menu.cache", icon: PhDatabase },
      ],
    },
    {
      id: "preferences",
      labelKey: "menuGroup.preferences",
      items: [
        { id: "startup", labelKey: "menu.startup", icon: PhPower },
        { id: "exit", labelKey: "menu.exit", icon: PhSignOut },
      ],
    },
  ],
  workshop: [
    {
      id: "workshopSources",
      labelKey: "menuGroup.workshopSources",
      items: [
        { id: "mount", labelKey: "menu.mount", icon: PhHardDrives },
        { id: "online", labelKey: "menu.online", icon: PhGlobe },
      ],
    },
    {
      id: "workshopAssets",
      labelKey: "menuGroup.workshopAssets",
      items: [
        { id: "collections", labelKey: "menu.collections", icon: PhFolderPlus },
        { id: "templates", labelKey: "menu.templates", icon: PhPackage },
      ],
    },
  ],
  workspace: [
    {
      id: "workspace",
      labelKey: "menuGroup.workspace",
      items: [
        { id: "prefs", labelKey: "menu.prefs", icon: PhSlidersHorizontal },
        { id: "theme", labelKey: "menu.theme", icon: PhPaintBrush },
      ],
    },
    {
      id: "run",
      labelKey: "menuGroup.run",
      items: [
        { id: "running", labelKey: "menu.running", icon: PhAppWindow },
        { id: "presets", labelKey: "menu.presets", icon: PhColumns },
        { id: "dock", labelKey: "menu.dock", icon: PhSquaresFour },
      ],
    },
    {
      id: "plugins",
      labelKey: "menuGroup.plugins",
      items: [{ id: "plugins", labelKey: "menu.plugins", icon: PhPuzzlePiece }],
    },
    {
      id: "data",
      labelKey: "menuGroup.data",
      items: [
        { id: "data", labelKey: "menu.data", icon: PhDatabase },
        { id: "trash", labelKey: "menu.trash", icon: PhTrash },
      ],
    },
    {
      id: "import",
      labelKey: "menuGroup.import",
      items: [{ id: "import", labelKey: "menu.import", icon: PhArrowSquareIn }],
    },
  ],
};
