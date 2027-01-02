// 插件侧内部监听器：上报页面状态、处理保留控制事件。
// 不依赖 DOM 全局对象，便于单测；页面事件的挂载放在 lifecycle.ts。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import { PLUGIN_METHOD_INTERNAL_PAGE_STATE } from "@cogx/shared/types/methods";
import {
  PLUGIN_INTERNAL_CONFIG_EVENT,
  PLUGIN_INTERNAL_DEVELOPER_EVENT,
  PLUGIN_INTERNAL_EVENT_PREFIX,
  PLUGIN_INTERNAL_INJECT_EVENT,
  PLUGIN_INTERNAL_NAVBAR_EVENT,
  PLUGIN_INTERNAL_RELOAD_EVENT,
  PLUGIN_INTERNAL_THEME_EVENT,
} from "@cogx/shared/types/events";
import type { PluginTransport } from "@src/transport/types";

export const INTERNAL_EVENT_PREFIX = PLUGIN_INTERNAL_EVENT_PREFIX;
// 自动重载、注入、导航栏与开发者模式内部事件名；由注入脚本消费，不投递给插件订阅。
export const INTERNAL_RELOAD_EVENT = PLUGIN_INTERNAL_RELOAD_EVENT;
export const INTERNAL_INJECT_EVENT = PLUGIN_INTERNAL_INJECT_EVENT;
export const INTERNAL_NAVBAR_EVENT = PLUGIN_INTERNAL_NAVBAR_EVENT;
export const INTERNAL_THEME_EVENT = PLUGIN_INTERNAL_THEME_EVENT;
export const INTERNAL_CONFIG_EVENT = PLUGIN_INTERNAL_CONFIG_EVENT;
export const INTERNAL_DEVELOPER_EVENT = PLUGIN_INTERNAL_DEVELOPER_EVENT;

/// 解析 `_cogx_inject` 帧里指定 target 的 CSS 载荷：不是该事件或 target 时返回 undefined，
/// `css` 为 null 表示卸载，为字符串表示更新。
export function parseInjectCssPayload(
  frame: { event: string; data: unknown },
  target: string,
): string | null | undefined {
  if (frame.event !== INTERNAL_INJECT_EVENT) {
    return undefined;
  }
  const data = frame.data;
  if (typeof data !== "object" || data === null) {
    return undefined;
  }
  const record = data as Record<string, unknown>;
  if (record["target"] !== target) {
    return undefined;
  }
  const css = record["css"];
  if (css === null) {
    return null;
  }
  return typeof css === "string" ? css : undefined;
}

/// 内部运行时环境：注入脚本用它上报页面可见性。
export interface InternalRuntimeOptions {
  transport: PluginTransport;
  isTop: boolean;
  getVisible: () => boolean;
  reloadPage?: () => void;
  /// 注入帧回调：顶层与 iframe 页面都会收到，由导航栏主题样式接收器消费。
  onInject?: (frame: PushFrame, payload: ArrayBuffer | null) => void;
  /// 导航栏开关推送回调。
  onNavbarState?: (enabled: boolean) => void;
  /// 页面主题样式链接推送回调。
  onThemeLinks?: (links: string[]) => void;
  /// 开发者模式开关推送回调。
  onDeveloperMode?: (enabled: boolean) => void;
}

/// 内部握手与保留事件处理器。
export interface InternalRuntime {
  readyParams(): Record<string, JsonValue>;
  handlePush(frame: PushFrame, payload?: ArrayBuffer | null): boolean;
  reportPageState(): void;
}

// 创建内部运行时：负责 ready 握手参数与页面状态同步。
export function createInternalRuntime(options: InternalRuntimeOptions): InternalRuntime {
  const { transport, isTop, getVisible } = options;
  const reloadPage =
    options.reloadPage ??
    (() => {
      window.location.reload();
    });

  function readyParams(): Record<string, JsonValue> {
    return {
      top: isTop,
      visible: getVisible(),
    };
  }

  // 页面状态同步：生命周期变化时立即上报，可见期间按宿主下发的间隔周期上报。
  function reportPageState(): void {
    if (!isTop) {
      return;
    }
    transport
      .request(PLUGIN_METHOD_INTERNAL_PAGE_STATE, {
        visible: getVisible(),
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
    if (frame.event === INTERNAL_NAVBAR_EVENT) {
      if (isTop && typeof frame.data === "object" && frame.data !== null) {
        const enabled = (frame.data as Record<string, unknown>)["enabled"];
        if (typeof enabled === "boolean") {
          options.onNavbarState?.(enabled);
        }
      }
      return true;
    }
    if (frame.event === INTERNAL_THEME_EVENT) {
      if (isTop && typeof frame.data === "object" && frame.data !== null) {
        const rawLinks = (frame.data as Record<string, unknown>)["links"];
        if (Array.isArray(rawLinks)) {
          const links = rawLinks.filter((item): item is string => typeof item === "string");
          options.onThemeLinks?.(links);
        }
      }
      return true;
    }
    if (frame.event === INTERNAL_DEVELOPER_EVENT) {
      if (isTop && typeof frame.data === "object" && frame.data !== null) {
        const enabled = (frame.data as Record<string, unknown>)["enabled"];
        if (typeof enabled === "boolean") {
          options.onDeveloperMode?.(enabled);
        }
      }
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
