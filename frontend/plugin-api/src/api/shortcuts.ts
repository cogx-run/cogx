// 插件快捷键运行时：按 meta.shortcuts 的 id 注册处理器，本地匹配插件快捷键并接收宿主全局事件推送。

import { PLUGIN_INTERNAL_SHORTCUT_EVENT } from "@cogx/shared/types/events";
import { acceleratorMatchesEvent } from "@cogx/shared/accelerator";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createApiError } from "@src/api/error";
import type { PluginShortcutMeta, ShortcutHandler, ShortcutsApi } from "@src/public-types";

/// 快捷键运行时：公开 on 之外的内部推送处理与清理入口。
export interface ShortcutsRuntime extends ShortcutsApi {
  handlePush(event: string, data: JsonValue): boolean;
  dispose(): void;
}

// 判断事件目标是否是可编辑控件：输入框内不拦截插件局部快捷键。
function isEditableTarget(target: EventTarget | null): boolean {
  if (target === null || !(target instanceof HTMLElement)) {
    return false;
  }
  if (target.isContentEditable) {
    return true;
  }
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}

// 创建插件快捷键运行时：局部快捷键在页面内监听 keydown，全局事件由宿主推送 `_cogx_shortcut`。
export function createShortcutsRuntime(
  metaShortcuts: readonly PluginShortcutMeta[],
): ShortcutsRuntime {
  const handlers = new Map<string, Set<ShortcutHandler>>();
  const localShortcuts = metaShortcuts.filter(
    (item) =>
      item.scope !== "global" && typeof item.default === "string" && item.default.length > 0,
  );

  // 注册处理器：先校验入参，返回只移除当前处理器的取消订阅函数。
  function on(id: unknown, handler: unknown): () => void {
    if (typeof id !== "string" || id.length === 0) {
      throw createApiError("INVALID_ARGUMENT", "shortcut id must be a non-empty string");
    }
    if (typeof handler !== "function") {
      throw createApiError("INVALID_ARGUMENT", "shortcut handler must be a function");
    }
    const typed = handler as ShortcutHandler;
    let set = handlers.get(id);
    if (set === undefined) {
      set = new Set();
      handlers.set(id, set);
    }
    set.add(typed);
    return () => {
      const current = handlers.get(id);
      if (current === undefined) {
        return;
      }
      current.delete(typed);
      if (current.size === 0) {
        handlers.delete(id);
      }
    };
  }

  // 依次调用指定 id 的处理器；单个处理器异常只写控制台日志。
  function dispatch(id: string): void {
    const set = handlers.get(id);
    if (set === undefined) {
      return;
    }
    for (const handler of Array.from(set)) {
      try {
        const result = handler();
        if (result instanceof Promise) {
          result.catch((error: unknown) => {
            console.warn("[cogx] shortcut handler failed", id, error);
          });
        }
      } catch (error) {
        console.warn("[cogx] shortcut handler failed", id, error);
      }
    }
  }

  // 页面内捕获阶段监听：命中声明的局部组合键后阻止默认行为并回调处理器。
  function onKeydown(event: KeyboardEvent): void {
    if (event.isComposing || event.repeat || localShortcuts.length === 0) {
      return;
    }
    if (isEditableTarget(event.target)) {
      return;
    }
    for (const item of localShortcuts) {
      if (item.default !== null && acceleratorMatchesEvent(item.default, event)) {
        event.preventDefault();
        event.stopPropagation();
        dispatch(item.id);
        return;
      }
    }
  }

  if (typeof window !== "undefined") {
    window.addEventListener("keydown", onKeydown, true);
  }

  // 处理宿主内部推送：只消费 `_cogx_shortcut`，载荷为 `{ id }`。
  function handlePush(event: string, data: JsonValue): boolean {
    if (event !== PLUGIN_INTERNAL_SHORTCUT_EVENT) {
      return false;
    }
    if (typeof data === "object" && data !== null && !Array.isArray(data)) {
      const id = (data as { [key: string]: JsonValue })["id"];
      if (typeof id === "string") {
        dispatch(id);
      }
    }
    return true;
  }

  function dispose(): void {
    if (typeof window !== "undefined") {
      window.removeEventListener("keydown", onKeydown, true);
    }
    handlers.clear();
  }

  return { on, handlePush, dispose };
}
