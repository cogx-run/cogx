// 宿主推送事件载荷类型：事件名与 Rust `HOST_PUSH_EVENTS` 一致，载荷字段与 Core 推送保持同步。

import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { WorkspaceTabView } from "@cogx/shared/types/WorkspaceTabView";

/// 导入进度推送载荷。
export interface ImportProgressEvent {
  staging_id: string;
  phase: string;
  current?: number;
  total?: number;
}

/// 宿主推送事件到载荷类型的映射。
export interface HostEventMap {
  "workspaces-changed": { workspace_id?: string; display_id?: string };
  "plugins-changed": { workspace_id?: string };
  "presets-changed": { workspace_id?: string };
  "dock-changed": { workspace_id?: string };
  "preset-focus": { workspace_id: string; preset_id: string };
  "settings-open": {
    workspace_id: string;
    plugin_id?: string | null;
    preset_id?: string | null;
    panel: string;
  };
  "permissions-changed": { workspace_id: string; plugin_id: string };
  "import-progress": ImportProgressEvent;
  "language-changed": { language: UiLanguage };
  "plugin-rate-limit": { workspace_id: string; plugin_id: string };
  "theme-changed": { workspace_id?: string | null };
  "theme-links": { links: string[] };
  "developer-mode-changed": { enabled: boolean };
  "workspace-tabs": {
    workspace_id: string;
    tabs: WorkspaceTabView[];
    active_tab_id: string | null;
  };
}
