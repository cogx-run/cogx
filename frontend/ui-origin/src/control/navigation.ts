// 控制中心侧栏导航模型：按域分组并把 Phosphor 图标绑定到菜单项。

import type { Component } from "vue";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { WorkshopGithubSourceView } from "@cogx/shared/types/WorkshopGithubSourceView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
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

/// CogX工坊动态侧栏：首页 + 本地源 / Github 源 / Steam 源 / 自定义源；分类标题只作分隔不可点击。
export function buildWorkshopNav(
  mountSources: MountSourceView[],
  workspaces: WorkspaceView[],
  githubSources: WorkshopGithubSourceView[] = [],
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
      items: [
        { id: "home", labelKey: "menu.workshopHome", icon: PhSquaresFour },
        { id: "develop", labelKey: "workshopNav.developPlugin", icon: PhWrench },
        { id: "publish", labelKey: "workshopNav.publish", icon: PhPackage },
      ],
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
        ...githubSources.map((source) => ({
          id: `github:${source.source_id}`,
          labelKey: "workshopNav.github",
          label: source.title.trim().length > 0 ? source.title : source.repo,
          icon: PhGlobe,
        })),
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
