// 工作区标签页模块：标签状态完全由 Rust 维护，前端只调用标签 API 并响应 `tab.changed` 推送。

import { ref } from "vue";
import type { Ref } from "vue";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { WorkspaceTabKind } from "@cogx/shared/types/WorkspaceTabKind";
import type { WorkspaceTabView } from "@cogx/shared/types/WorkspaceTabView";
import type { WorkspaceTabsResult } from "@cogx/shared/types/WorkspaceTabsResult";
import type { HostClient } from "@cogx/ui-api";

/// 工作区标签页控制器：读取 Rust 标签状态、订阅推送并转发激活/关闭/打开文件动作。
export interface WorkspaceTabsController {
  /// 当前工作区标签页列表。
  tabs: Ref<WorkspaceTabView[]>;
  /// 当前激活标签页标识。
  activeTabId: Ref<string | null>;
  /// 从 Rust 拉取一次标签快照。
  load(): Promise<void>;
  /// 激活指定标签页。
  activate(tabId: string): Promise<void>;
  /// 关闭指定标签页。
  close(tabId: string): Promise<void>;
  /// 按给定标识顺序重排标签页（仅内存）。
  reorder(tabIds: string[]): Promise<void>;
  /// 关闭全部标签页（含文件预览）。
  closeAll(): Promise<void>;
  /// 请求 Rust 解析文件处理器并打开文件标签页。
  openFile(path: string): Promise<void>;
}

// 把未知值解析成合法标签类型；非法值返回 null。
function parseTabKind(raw: unknown): WorkspaceTabKind | null {
  if (raw === "file" || raw === "plugin" || raw === "preset") {
    return raw;
  }
  return null;
}

// 把未知值解析成可选字符串字段。
function optionalString(raw: unknown): string | null {
  return typeof raw === "string" && raw.length > 0 ? raw : null;
}

// 把 Rust 返回或推送的单条标签解析成强类型视图；字段缺失返回 null。
export function parseWorkspaceTab(raw: unknown): WorkspaceTabView | null {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    return null;
  }
  const record = raw as Record<string, unknown>;
  const tabId = optionalString(record["tab_id"]);
  const kind = parseTabKind(record["kind"]);
  const title = typeof record["title"] === "string" ? record["title"] : "";
  const renderer = typeof record["renderer"] === "string" ? record["renderer"] : "";
  if (tabId === null || kind === null || renderer.length === 0) {
    return null;
  }
  return {
    tab_id: tabId,
    kind,
    title,
    path: optionalString(record["path"]),
    plugin_id: optionalString(record["plugin_id"]),
    preset_id: optionalString(record["preset_id"]),
    renderer,
    editable: record["editable"] === true,
  };
}

// 把原始标签数组解析成有效标签列表；非数组返回空列表。
function parseTabList(rawTabs: unknown): WorkspaceTabView[] {
  const tabs: WorkspaceTabView[] = [];
  if (Array.isArray(rawTabs)) {
    for (const item of rawTabs) {
      const parsed = parseWorkspaceTab(item);
      if (parsed !== null) {
        tabs.push(parsed);
      }
    }
  }
  return tabs;
}

// 解析标签列表结果：统一响应壳使用 items；非法输入回落空列表。
export function parseWorkspaceTabsResult(raw: unknown): WorkspaceTabsResult {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    return { items: [], active_tab_id: null };
  }
  const record = raw as Record<string, unknown>;
  return {
    items: parseTabList(record["items"]),
    active_tab_id: optionalString(record["active_tab_id"]),
  };
}

// 解析 `tab.changed` 推送：只接受属于当前工作区的载荷，推送键仍为 tabs。
export function parseWorkspaceTabsPush(
  data: JsonValue,
  workspaceId: string,
): WorkspaceTabsResult | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  const record = data as Record<string, unknown>;
  if (record["workspace_id"] !== workspaceId) {
    return null;
  }
  return {
    items: parseTabList(record["tabs"]),
    active_tab_id: optionalString(record["active_tab_id"]),
  };
}

/// 创建指定工作区的标签页控制器：订阅 `tab.changed` 并暴露标签动作。
export function createWorkspaceTabs(
  client: HostClient,
  workspaceId: string,
): WorkspaceTabsController {
  const tabs = ref<WorkspaceTabView[]>([]);
  const activeTabId = ref<string | null>(null);

  function apply(result: WorkspaceTabsResult): void {
    tabs.value = result.items;
    activeTabId.value = result.active_tab_id;
  }

  client.onPush("tab.changed", (data) => {
    const parsed = parseWorkspaceTabsPush(data, workspaceId);
    if (parsed !== null) {
      apply(parsed);
    }
  });

  async function load(): Promise<void> {
    const result = await client.api.tab.list({ workspace_id: workspaceId });
    apply(parseWorkspaceTabsResult(result));
  }

  // 重连后补拉一次标签快照，避免断线期间漏掉 workspace-tabs 推送。
  client.onOpen(() => {
    void load().catch(() => {
      // 重连补拉失败不阻塞窗口，后续推送或手动操作会再次刷新。
    });
  });

  async function activate(tabId: string): Promise<void> {
    const result = await client.api.tab.activate({
      workspace_id: workspaceId,
      tab_id: tabId,
    });
    apply(parseWorkspaceTabsResult(result));
  }

  async function close(tabId: string): Promise<void> {
    const result = await client.api.tab.close({
      workspace_id: workspaceId,
      tab_id: tabId,
    });
    apply(parseWorkspaceTabsResult(result));
  }

  async function reorder(tabIds: string[]): Promise<void> {
    const result = await client.api.tab.reorder({
      workspace_id: workspaceId,
      tab_ids: tabIds,
    });
    apply(parseWorkspaceTabsResult(result));
  }

  async function closeAll(): Promise<void> {
    const result = await client.api.tab.close_all({ workspace_id: workspaceId });
    apply(parseWorkspaceTabsResult(result));
  }

  async function openFile(path: string): Promise<void> {
    const result = await client.api.file.open({ workspace_id: workspaceId, path });
    apply(parseWorkspaceTabsResult(result));
  }

  return { tabs, activeTabId, load, activate, close, reorder, closeAll, openFile };
}
