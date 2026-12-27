// 侧栏偏好持久化：折叠状态与展开宽度写入 settings.json，写入串行化并合并连续变更。

import { ref } from "vue";
import type { SettingsSetParams } from "@cogx/shared/types/SettingsSetParams";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";

/// 侧栏展开宽度允许范围（像素），与 Rust 侧夹取范围保持一致。
export const SIDEBAR_WIDTH_MIN = 180;
export const SIDEBAR_WIDTH_MAX = 420;

// 把侧栏宽度限制在可拖动范围内。
export function clampSidebarWidth(width: number): number {
  if (!Number.isFinite(width)) {
    return SIDEBAR_WIDTH_MIN;
  }
  return Math.min(SIDEBAR_WIDTH_MAX, Math.max(SIDEBAR_WIDTH_MIN, Math.round(width)));
}

type SidebarKind = "control" | "workspace";

const SIDEBAR_DEFAULTS: Record<
  SidebarKind,
  {
    collapsedKey: "control_sidebar_collapsed" | "workspace_sidebar_collapsed";
    widthKey: "control_sidebar_width" | "workspace_sidebar_width";
    width: number;
  }
> = {
  control: {
    collapsedKey: "control_sidebar_collapsed",
    widthKey: "control_sidebar_width",
    width: 220,
  },
  workspace: {
    collapsedKey: "workspace_sidebar_collapsed",
    widthKey: "workspace_sidebar_width",
    width: 240,
  },
};

/// 创建侧栏偏好状态：折叠、宽度与持久化；错误通过 onError 反馈。
export function useSidebarPreference(
  client: HostClient,
  kind: SidebarKind,
  onError: (message: string) => void,
) {
  const config = SIDEBAR_DEFAULTS[kind];
  const collapsed = ref(false);
  const width = ref(config.width);
  let persisting = false;
  let dirty = false;

  function buildPatch(): SettingsSetParams {
    if (kind === "control") {
      return {
        control_sidebar_collapsed: collapsed.value,
        control_sidebar_width: width.value,
      };
    }
    return {
      workspace_sidebar_collapsed: collapsed.value,
      workspace_sidebar_width: width.value,
    };
  }

  async function persist(): Promise<void> {
    if (persisting) {
      dirty = true;
      return;
    }
    persisting = true;
    try {
      do {
        dirty = false;
        try {
          await client.api.settings.set(buildPatch());
        } catch (error) {
          onError(errorMessage(error));
        }
      } while (dirty);
    } finally {
      persisting = false;
    }
  }

  async function load(): Promise<void> {
    try {
      const result = await client.api.settings.get();
      collapsed.value = result.settings[config.collapsedKey];
      width.value = clampSidebarWidth(result.settings[config.widthKey]);
    } catch {
      // 读取失败保持默认展开与默认宽度，不阻塞窗口。
    }
  }

  async function setCollapsed(next: boolean): Promise<void> {
    collapsed.value = next;
    await persist();
  }

  // 拖动过程中只更新本地宽度，松手后再调用 saveWidth 写盘。
  function setWidth(next: number): void {
    width.value = clampSidebarWidth(next);
  }

  async function saveWidth(): Promise<void> {
    await persist();
  }

  return { collapsed, width, load, setCollapsed, setWidth, saveWidth };
}
