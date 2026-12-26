// 侧栏折叠状态持久化：读取 settings.json 对应字段，并在切换时串行写盘。

import { ref } from "vue";
import type { Ref } from "vue";
import type { SettingsSetParams } from "@cogx/shared/types/SettingsSetParams";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";

/// 侧栏折叠设置项键名：控制中心与工作区主窗各存一份。
export type SidebarCollapsedKey = "control_sidebar_collapsed" | "workspace_sidebar_collapsed";

/// 侧栏折叠状态句柄：响应式状态、初始读取与切换写盘。
export interface SidebarPreference {
  collapsed: Ref<boolean>;
  load(): Promise<void>;
  setCollapsed(next: boolean): Promise<void>;
}

/// 创建设置项对应的侧栏折叠状态；写入串行化并合并连续切换，错误通过 onError 反馈。
export function useSidebarPreference(
  client: HostClient,
  key: SidebarCollapsedKey,
  onError: (message: string) => void,
): SidebarPreference {
  const collapsed = ref(false);
  let persisting = false;
  let dirty = false;

  async function persist(): Promise<void> {
    if (persisting) {
      dirty = true;
      return;
    }
    persisting = true;
    try {
      do {
        dirty = false;
        const patch: SettingsSetParams =
          key === "control_sidebar_collapsed"
            ? { control_sidebar_collapsed: collapsed.value }
            : { workspace_sidebar_collapsed: collapsed.value };
        try {
          await client.api.settings.set(patch);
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
      collapsed.value = result.settings[key];
    } catch {
      // 读取失败保持默认展开，不阻塞窗口。
    }
  }

  async function setCollapsed(next: boolean): Promise<void> {
    collapsed.value = next;
    await persist();
  }

  return { collapsed, load, setCollapsed };
}
