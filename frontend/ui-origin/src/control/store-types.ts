// 控制中心状态仓库类型：路由域、插件定位请求与对外状态接口定义。

import type { ComputedRef, Ref } from "vue";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import type { WorkshopGithubSourceView } from "@cogx/shared/types/WorkshopGithubSourceView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { HostClient } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";

export type DomainKey = "global" | "workshop" | "workspace";

/// 工坊占位页标题对应的翻译键。
const WORKSHOP_TITLE_KEYS: Record<string, string> = {
  online: "workshopPlaceholder.onlineTitle",
  collections: "workshopPlaceholder.collectionsTitle",
  templates: "workshopPlaceholder.templatesTitle",
};

/// 取工坊占位页标题的翻译键；未登记返回空实现标记。
export function workshopTitleKey(menuId: string): string {
  return WORKSHOP_TITLE_KEYS[menuId] ?? "shell.placeholderTitle";
}

/// 控制中心插件/预设面板定位请求：来自 settings-open 推送。
export interface PluginSettingsFocus {
  workspace_id: string;
  plugin_id: string;
  preset_id: string;
  panel: string;
  nonce: number;
}

/// 控制中心可独立刷新的数据分片，与 ui-api 区域一一对应。
export type SliceKey =
  | "workspaces"
  | "plugins"
  | "running"
  | "presets"
  | "dock"
  | "themes"
  | "globalThemes"
  | "settings"
  | "uis"
  | "mountSources"
  | "githubSources";

/// 控制中心路由与数据状态：当前全域菜单、工作区选择与共享数据切片。
export interface ControlStore {
  client: HostClient;
  workspaces: Ref<WorkspaceView[]>;
  selectedWorkspaceId: Ref<string | null>;
  domain: Ref<DomainKey>;
  activeMenu: Ref<string>;
  focusWorkspaceAdd: Ref<number>;
  settingsFocus: Ref<PluginSettingsFocus | null>;
  guideOpen: Ref<boolean>;
  workspaceChoosePulse: Ref<boolean>;
  selectedWorkspace: ComputedRef<WorkspaceView | null>;
  plugins: Ref<PluginViewModel[]>;
  running: Ref<RunningPluginView[]>;
  presets: Ref<PresetView[]>;
  dock: Ref<DockConfig>;
  themes: Ref<ThemeView[]>;
  themeBasePreview: Ref<ThemePreviewView | null>;
  globalThemes: Ref<ThemeView[]>;
  globalThemeBasePreview: Ref<ThemePreviewView | null>;
  settings: Ref<GlobalSettings | null>;
  uis: Ref<UiView[]>;
  mountSources: Ref<MountSourceView[]>;
  githubSources: Ref<WorkshopGithubSourceView[]>;
  getDraft(key: string): string | undefined;
  setDraft(key: string, value: string): void;
  initialize(preferredId?: string | null): Promise<void>;
  refreshWorkspaces(preferredId?: string | null): Promise<void>;
  refreshPlugins(): Promise<void>;
  refreshRunning(): Promise<void>;
  refreshPresets(): Promise<void>;
  refreshDock(): Promise<void>;
  refreshThemes(): Promise<void>;
  refreshGlobalThemes(): Promise<void>;
  refreshSettings(): Promise<void>;
  refreshUis(): Promise<void>;
  refreshMountSources(): Promise<void>;
  refreshGithubSources(): Promise<void>;
  setNotice(message: string | null): void;
  selectMenu(menu: string): void;
  switchDomain(domain: DomainKey, workspaceId?: string | null, menu?: string): void;
  openWorkspaceDomain(workspaceId: string, menu?: string): void;
  addWorkspace(): void;
  openGuide(): void;
  closeGuide(): void;
  requestWorkspaceChoosePulse(): void;
  clearWorkspaceChoosePulse(): void;
  dispose(): void;
}
