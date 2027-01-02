// 控制中心侧栏导航模型：按域分组并把 Phosphor 图标绑定到菜单项。

import type { Component } from "vue";
import {
  PhAppWindow,
  PhArchive,
  PhArrowSquareIn,
  PhColumns,
  PhDatabase,
  PhFolderOpen,
  PhFolders,
  PhGlobe,
  PhHardDrives,
  PhKeyboard,
  PhMonitor,
  PhPackage,
  PhPaintBrush,
  PhPalette,
  PhPower,
  PhPuzzlePiece,
  PhRobot,
  PhRocketLaunch,
  PhScroll,
  PhSignOut,
  PhSlidersHorizontal,
  PhSquaresFour,
  PhTranslate,
  PhTrash,
  PhWrench,
} from "@phosphor-icons/vue";
import type { DomainKey } from "@src/control/store";

/// 侧栏菜单项：菜单标识、文案键或动态文案与图标组件。
export interface NavItem {
  id: string;
  labelKey: string;
  label?: string;
  icon: Component;
}

/// 侧栏分组：分组标识、分组标题键与组内菜单。
export interface NavGroup {
  id: string;
  labelKey: string;
  items: NavItem[];
}

/// CogX工坊固定侧栏：首页、插件开发、发布插件、工作区私有源、挂载源、Github 源、Steam 源、自定义源。
export function buildWorkshopNav(): NavGroup[] {
  return [
    {
      id: "workshop",
      labelKey: "",
      items: [
        { id: "home", labelKey: "menu.workshopHome", icon: PhSquaresFour },
        { id: "develop", labelKey: "workshopNav.developPlugin", icon: PhWrench },
        { id: "publish", labelKey: "workshopNav.publish", icon: PhPackage },
        { id: "workspace-source", labelKey: "workshopNav.workspaceSource", icon: PhFolders },
        { id: "mount", labelKey: "workshopNav.mount", icon: PhHardDrives },
        { id: "github", labelKey: "workshopNav.github", icon: PhGlobe },
        { id: "steam", labelKey: "workshopNav.steam", icon: PhPackage },
        { id: "custom", labelKey: "workshopNav.custom", icon: PhSquaresFour },
      ],
    },
  ];
}

/// 全局与工作区两个域的侧栏分组配置；工坊由 `buildWorkshopNav` 动态生成，不走静态表。
export const CONTROL_NAV: Record<Exclude<DomainKey, "workshop">, NavGroup[]> = {
  global: [
    {
      id: "assistant",
      labelKey: "",
      items: [{ id: "helper", labelKey: "menu.aiHelper", icon: PhRobot }],
    },
    {
      id: "workspace",
      labelKey: "menuGroup.workspace",
      items: [{ id: "workspaces", labelKey: "menu.workspaces", icon: PhFolders }],
    },
    {
      id: "interface",
      labelKey: "menuGroup.interface",
      items: [
        { id: "language", labelKey: "menu.language", icon: PhTranslate },
        { id: "appearance", labelKey: "menu.appearance", icon: PhPalette },
        { id: "wallpaper", labelKey: "menu.wallpaperMode", icon: PhMonitor },
        { id: "shortcuts", labelKey: "menu.shortcuts", icon: PhKeyboard },
      ],
    },
    {
      id: "system",
      labelKey: "menuGroup.system",
      items: [
        { id: "startup", labelKey: "menu.startup", icon: PhPower },
        { id: "system", labelKey: "menu.system", icon: PhWrench },
        { id: "launchers", labelKey: "menu.launchers", icon: PhRocketLaunch },
        { id: "proxy", labelKey: "menu.proxy", icon: PhGlobe },
        { id: "exit", labelKey: "menu.exit", icon: PhSignOut },
      ],
    },
    {
      id: "data",
      labelKey: "menuGroup.data",
      items: [
        { id: "logs", labelKey: "menu.logs", icon: PhScroll },
        { id: "backups", labelKey: "menu.backups", icon: PhArchive },
        { id: "cache", labelKey: "menu.cache", icon: PhDatabase },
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
        { id: "files", labelKey: "menu.files", icon: PhFolderOpen },
      ],
    },
    {
      id: "run",
      labelKey: "menuGroup.run",
      items: [
        { id: "running", labelKey: "menu.running", icon: PhAppWindow },
        { id: "presets", labelKey: "menu.presets", icon: PhColumns },
        { id: "dock", labelKey: "menu.dock", icon: PhSquaresFour },
        { id: "plugins", labelKey: "menu.plugins", icon: PhPuzzlePiece },
      ],
    },
    {
      id: "content",
      labelKey: "menuGroup.content",
      items: [
        { id: "import", labelKey: "menu.import", icon: PhArrowSquareIn },
        { id: "data", labelKey: "menu.data", icon: PhDatabase },
        { id: "trash", labelKey: "menu.trash", icon: PhTrash },
      ],
    },
  ],
};
