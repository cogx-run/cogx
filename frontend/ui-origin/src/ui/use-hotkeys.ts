// 窗口级应用内快捷键：读取宿主绑定表、订阅变更，并在当前窗口 capture 阶段按动作分派。
// 仅匹配 `in_app` 中 enabled 的行；输入框、可编辑区域、模态弹窗与输入法组合期间一律不触发。

import { onBeforeUnmount, onMounted, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import type { ShortcutBinding } from "@cogx/shared/types/ShortcutBinding";
import type { ShortcutListResult } from "@cogx/shared/types/ShortcutListResult";
import { acceleratorMatchesEvent, isMacPlatform } from "@cogx/shared/accelerator";
import { isEditableTarget } from "@cogx/shared/editable-target";

/// 快捷键处理器表：键为事件标识（如 workspace.tab.next），值为当前窗口的动作。
export type HotkeyHandlers = Record<string, () => void>;

// 判断快捷键目标是否应跳过：可编辑区域、模态弹窗或显式标记忽略的元素。
export function isBlockedTarget(target: EventTarget | null): boolean {
  if (isEditableTarget(target)) {
    return true;
  }
  if (target === null || typeof HTMLElement === "undefined" || !(target instanceof HTMLElement)) {
    return false;
  }
  return target.closest('[role="dialog"], [role="alertdialog"], [data-hotkey-ignore]') !== null;
}

/// 注册当前窗口的应用内快捷键：挂载时拉取绑定表并监听 keydown，卸载时清理。
export function useHotkeys(client: HostClient, handlers: HotkeyHandlers) {
  const bindings = ref<ShortcutBinding[]>([]);
  const mac = isMacPlatform();

  function apply(result: ShortcutListResult): void {
    bindings.value = result.in_app.filter(
      (binding) => binding.enabled && binding.accelerator.length > 0,
    );
  }

  async function load(): Promise<void> {
    try {
      apply(await client.api.shortcut.list());
    } catch {
      // 读取失败保持空表，不阻塞窗口；重连或收到推送后会再次刷新。
    }
  }

  const disposePush = client.onPush("shortcut.changed", (result) => {
    apply(result);
  });
  const disposeOpen = client.onOpen(() => {
    void load();
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.isComposing || event.repeat) {
      return;
    }
    if (isBlockedTarget(event.target)) {
      return;
    }
    // 模态弹窗打开时不让窗口快捷键穿透到页面。
    if (
      document.querySelector(
        '[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]',
      ) !== null
    ) {
      return;
    }
    for (const binding of bindings.value) {
      if (!acceleratorMatchesEvent(binding.accelerator, event, mac)) {
        continue;
      }
      const runnable = binding.events.filter((id) => handlers[id] !== undefined);
      if (runnable.length === 0) {
        continue;
      }
      event.preventDefault();
      event.stopPropagation();
      for (const id of runnable) {
        try {
          handlers[id]?.();
        } catch (error) {
          console.warn("[cogx] hotkey handler failed", id, error);
        }
      }
      return;
    }
  }

  onMounted(() => {
    window.addEventListener("keydown", onKeydown, true);
    void load();
  });

  onBeforeUnmount(() => {
    window.removeEventListener("keydown", onKeydown, true);
    disposePush();
    disposeOpen();
  });

  return { bindings, reload: load };
}
