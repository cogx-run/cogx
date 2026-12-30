// 前端单元测试共享夹具：插件、预设、程序启动器与工作区视图的默认构造。

import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { PluginViewModel } from "@src/ui/plugin-model";

/// 构造测试插件视图；未指定字段使用默认值。
export function makePlugin(id: string, overrides: Partial<PluginViewModel> = {}): PluginViewModel {
  return {
    plugin_id: id,
    source: "local",
    plugin_name: id.split(".")[1] ?? "plugin",
    title: id,
    description: "",
    version: "1.0.0",
    icon: null,
    icon_path: null,
    default_mode: "dock",
    is_weblet: false,
    navbar: false,
    configurable: false,
    authorized_network: false,
    authorized_workspace: false,
    quota_mb: 1024,
    code_bytes: 0,
    data_bytes: 0,
    installed: true,
    added: true,
    enabled: true,
    auto_reload: false,
    running: false,
    running_mode: null,
    running_preset_id: null,
    launch_id: 0,
    state: null,
    domain: `${id}.localhost`,
    meta: null,
    record: null,
    author: "",
    keywords: [],
    ...overrides,
  };
}

/// 构造测试预设视图；未指定字段使用默认值。
export function makePreset(id: string, overrides: Partial<PresetView> = {}): PresetView {
  return {
    preset_id: id,
    name: id,
    mode: "dock",
    layout: "two",
    panel_slots: [null, null],
    solo_slots: [],
    running: false,
    running_place: null,
    ...overrides,
  };
}

/// 构造测试程序启动器视图；未指定字段使用默认值。
export function makeLauncher(id: string, overrides: Partial<LauncherView> = {}): LauncherView {
  return {
    launcher_id: id,
    name: id,
    icon: null,
    target: `/tmp/${id}`,
    args: "",
    sources: ["manual"],
    kind: "exe",
    open_directory: false,
    open_files: [],
    publisher: null,
    version: null,
    install_dir: null,
    ...overrides,
  };
}

/// 构造测试工作区视图。
export function makeWorkspace(id: string): WorkspaceView {
  return {
    workspace_id: id,
    name: id,
    path: `/tmp/${id}`,
    last_opened_at: null,
    open: false,
    missing: false,
    preferences: {
      clear_auth_on_update: true,
      open_with: ["explorer"],
      keep_tabs_on_close: true,
      auto_start: [],
      file_open: {
        default_launchers: [],
        directory_launchers: [],
        rules: [
          { extension: ".html", fixed: true, preview: true, launchers: [] },
          { extension: ".htm", fixed: true, preview: true, launchers: [] },
        ],
      },
      theme: "",
      theme_schedule: { enabled: false, rules: [] },
    },
    has_private_plugins: false,
  };
}
