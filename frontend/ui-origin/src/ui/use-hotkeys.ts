// 窗口级应用内快捷键：读取宿主绑定表、订阅变更，并在当前窗口 capture 阶段按动作分派。
// 仅匹配 `in_app` 中 enabled 的行；输入框、可编辑区域、模态弹窗与输入法组合期间一律不触发。

import { onBeforeUnmount, onMounted, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import type { ShortcutBinding } from "@cogx/shared/types/ShortcutBinding";
import type { ShortcutListResult } from "@cogx/shared/types/ShortcutListResult";
import { acceleratorMatchesEvent, isMacPlatform } from "@cogx/shared/accelerator";

/// 快捷键处理器表：键为事件标识（如 workspace.tab.next），值为当前窗口的动作。
export type HotkeyHandlers = Record<string, () => void>;

// 判断事件目标是否位于输入或可编辑区域：快捷键在这些区域不生效。
export function isEditableTarget(target: EventTarget | null): boolean {
  if (target === null || !(target instanceof HTMLElement)) {
    return false;
  }
  if (target.isContentEditable) {
    return true;
  }
  const tag = target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  return (
    target.closest(
      '[contenteditable="true"], [role="dialog"], [role="alertdialog"], [data-hotkey-ignore]',
    ) !== null
  );
}

/// 注册当前窗口的应用内快捷键：挂载时拉取绑定表并监听 keydown，卸载时清理。
export function useHotkeys(client: HostClient, handlers: HotkeyHandlers) {
  const bindings = ref<ShortcutBinding[]>([]);
  const mac = isMacPlatform();

  function apply(result: ShortcutListResult): void {
    bindings.value = result.in_app.filter((binding) => binding.enabled);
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
  client.onOpen(() => {
    void load();
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.isComposing || event.repeat) {
      return;
    }
    if (isEditableTarget(event.target)) {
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
  });

  return { bindings, reload: load };
}
