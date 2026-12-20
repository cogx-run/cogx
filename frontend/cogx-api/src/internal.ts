// 插件侧内部监听器：上报页面状态、处理保留控制事件。
// 不依赖 DOM 全局对象，便于单测；页面事件的挂载放在 lifecycle.ts。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { PushFrame } from "@shared/types/PushFrame";
import type { PluginTransport } from "@src/transport/types";

export const INTERNAL_EVENT_PREFIX = "_cogx_";
// 自动重载与注入内部事件名；由注入脚本消费，不投递给插件订阅。
export const INTERNAL_RELOAD_EVENT = "_cogx_reload";
export const INTERNAL_INJECT_EVENT = "_cogx_inject";

/// 内部运行时环境：注入脚本用它上报页面可见性、焦点与文档状态。
export interface InternalRuntimeOptions {
  transport: PluginTransport;
  isTop: boolean;
  getVisible: () => boolean;
  getFocused: () => boolean;
  getReadyState: () => string;
  reloadPage?: () => void;
  /// 注入帧回调：顶层与 iframe 页面都会收到，由注入管理器消费。
  onInject?: (frame: PushFrame, payload: ArrayBuffer | null) => void;
}

/// 内部握手与保留事件处理器。
export interface InternalRuntime {
  readyParams(): Record<string, JsonValue>;
  handlePush(frame: PushFrame, payload?: ArrayBuffer | null): boolean;
  reportPageState(): void;
}

// 创建内部运行时：负责 ready 握手参数与页面状态同步。
export function createInternalRuntime(options: InternalRuntimeOptions): InternalRuntime {
  const { transport, isTop, getVisible, getFocused, getReadyState } = options;
  const reloadPage =
    options.reloadPage ??
    (() => {
      window.location.reload();
    });

  function readyParams(): Record<string, JsonValue> {
    return {
      top: isTop,
      visible: getVisible(),
      focused: getFocused(),
      ready_state: getReadyState(),
    };
  }

  // 页面状态同步：生命周期变化时立即上报，可见期间按宿主下发的间隔周期上报。
  function reportPageState(): void {
    if (!isTop) {
      return;
    }
    transport
      .request("internal.page_state", {
        top: isTop,
        visible: getVisible(),
        focused: getFocused(),
        ready_state: getReadyState(),
      })
      .catch(() => {
        // 状态上报是旁路，失败不阻断插件。
      });
  }

  // 返回 true 表示该推送属于内部保留事件，不再分发给插件订阅。
  function handlePush(frame: PushFrame, payload?: ArrayBuffer | null): boolean {
    if (!frame.event.startsWith(INTERNAL_EVENT_PREFIX)) {
      return false;
    }
    if (frame.event === INTERNAL_INJECT_EVENT) {
      options.onInject?.(frame, payload ?? null);
      return true;
    }
    if (!isTop) {
      return true;
    }
    if (frame.event === INTERNAL_RELOAD_EVENT) {
      reloadPage();
      return true;
    }
    return true;
  }

  return { readyParams, handlePush, reportPageState };
}
