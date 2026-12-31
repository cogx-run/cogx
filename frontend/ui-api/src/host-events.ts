// 宿主推送事件载荷类型：事件名与 Rust `HOST_PUSH_EVENTS` 一致，载荷字段与 Core 推送保持同步；
// 请求事件的类型映射由 Rust 事件表生成到 `@cogx/shared/types/host_events` 的 `HostEventMap`。

import type { HOST_PUSH_EVENTS } from "@cogx/shared/types/events";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { WorkspaceTabView } from "@cogx/shared/types/WorkspaceTabView";
import type { ShortcutListResult } from "@cogx/shared/types/ShortcutListResult";

/// 导入进度推送载荷。
export interface ImportProgressEvent {
  staging_id: string;
  phase: string;
  current?: number;
  total?: number;
}

/// 宿主推送事件到载荷类型的映射。
export interface HostPushMap {
  "workspace.changed": { workspace_id?: string; display_id?: string };
  "plugin.changed": { workspace_id?: string };
  "preset.changed": { workspace_id?: string };
  "dock.changed": { workspace_id?: string };
  "view.focus_preset": { workspace_id: string; preset_id: string };
  "view.settings_requested": {
    workspace_id: string;
    plugin_id?: string | null;
    preset_id?: string | null;
    panel: string;
  };
  "permission.changed": { workspace_id: string; plugin_id: string };
  "import.progress": ImportProgressEvent;
  "language.changed": { language: UiLanguage };
  "plugin.rate_limited": { workspace_id: string; plugin_id: string };
  "theme.changed": { workspace_id?: string | null };
  "theme.links_changed": { links: string[] };
  "developer_mode.changed": { enabled: boolean };
  "tab.changed": {
    workspace_id: string;
    tabs: WorkspaceTabView[];
    active_tab_id: string | null;
  };
  "shortcut.changed": ShortcutListResult;
}

// 编译期覆盖断言：HostPushMap 的键必须与 Rust 生成的 HOST_PUSH_EVENTS 完全一致，任一侧漏改都会让 tsc 报错。
type PushEventName = (typeof HOST_PUSH_EVENTS)[number];
type MissingPushPayload = Exclude<PushEventName, keyof HostPushMap>;
type ExtraPushPayload = Exclude<keyof HostPushMap, PushEventName>;
type AssertNever<T extends never> = T;
/** 推送载荷映射与生成事件名清单的覆盖检查；不通过时本类型无法成立。 */
export type HostPushMapCoverageCheck = AssertNever<MissingPushPayload | ExtraPushPayload>;
