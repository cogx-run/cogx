// 控制中心侧栏导航模型：按域分组并把 Phosphor 图标绑定到菜单项。

import type { Component } from "vue";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import {
  PhAppWindow,
  PhArchive,
  PhArrowSquareIn,
  PhColumns,
  PhDatabase,
  PhFolderOpen,
  PhFolderPlus,
  PhFolders,
  PhGlobe,
  PhHardDrives,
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
  PhTabs,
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

/// CogX工坊动态侧栏：首页 + 本地源 / Github 源 / Steam 源 / 自定义源；分类标题只作分隔不可点击。
export function buildWorkshopNav(
  mountSources: MountSourceView[],
  workspaces: WorkspaceView[],
): NavGroup[] {
  const localItems: NavItem[] = [
    { id: "mount", labelKey: "workshopNav.registerMount", icon: PhHardDrives },
  ];
  for (const source of mountSources) {
    const segments = source.path.split(/[\\/]/).filter((part) => part.length > 0);
    const fallback = segments[segments.length - 1] ?? source.source_id;
    const title = source.title.trim();
    const name = title.length > 0 ? title : fallback;
    localItems.push({
      id: `mount:${source.source_id}`,
      labelKey: "menu.mount",
      label: name,
      icon: PhHardDrives,
    });
  }
  for (const workspace of workspaces) {
    if (!workspace.has_private_plugins) {
      continue;
    }
    localItems.push({
      id: `workspace-source:${workspace.workspace_id}`,
      labelKey: "menu.prefs",
      label: workspace.name,
      icon: PhFolders,
    });
  }
  return [
    {
      id: "home",
      labelKey: "workshopNav.homeGroup",
      items: [{ id: "home", labelKey: "menu.workshopHome", icon: PhSquaresFour }],
    },
    {
      id: "local",
      labelKey: "workshopNav.local",
      items: localItems,
    },
    {
      id: "github",
      labelKey: "workshopNav.github",
      items: [
        { id: "github:register", labelKey: "workshopNav.registerGithub", icon: PhGlobe },
        { id: "github:cogx-run", labelKey: "workshopNav.github", label: "cogx-run", icon: PhGlobe },
      ],
    },
    {
      id: "steam",
      labelKey: "workshopNav.steam",
      items: [
        { id: "steam:dlc", labelKey: "workshopNav.steamDlc", icon: PhPackage },
        { id: "steam:workshop", labelKey: "workshopNav.steamWorkshop", icon: PhPackage },
      ],
    },
    {
      id: "custom",
      labelKey: "workshopNav.custom",
      items: [
        { id: "custom:register", labelKey: "workshopNav.registerCustom", icon: PhSquaresFour },
      ],
    },
  ];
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
        { id: "tabs", labelKey: "menu.tabs", icon: PhTabs },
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
