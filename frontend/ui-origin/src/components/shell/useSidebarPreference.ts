// 侧栏偏好：展开宽度写入 settings.json 持久化，展开/收起状态只保留在当前窗口内，不落盘。

import { ref } from "vue";
import type { SettingsUpdateParams } from "@cogx/shared/types/SettingsUpdateParams";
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
    widthKey: "control_sidebar_width" | "workspace_sidebar_width";
    width: number;
  }
> = {
  control: {
    widthKey: "control_sidebar_width",
    width: 220,
  },
  workspace: {
    widthKey: "workspace_sidebar_width",
    width: 240,
  },
};

/// 创建侧栏偏好状态：折叠只在当前窗口内生效，宽度持久化；错误通过 onError 反馈。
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

  function buildPatch(): SettingsUpdateParams {
    if (kind === "control") {
      return { control_sidebar_width: width.value };
    }
    return { workspace_sidebar_width: width.value };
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
          await client.api.settings.update(buildPatch());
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
      width.value = clampSidebarWidth(result.settings[config.widthKey]);
    } catch {
      // 读取失败保持默认展开与默认宽度，不阻塞窗口。
    }
  }

  // 展开/收起只改当前窗口状态，不写盘。
  function setCollapsed(next: boolean): void {
    collapsed.value = next;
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
