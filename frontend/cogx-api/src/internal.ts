// 插件侧内部监听器：响应宿主心跳、上报页面状态、处理保留控制事件。
// 不依赖 DOM 全局对象，便于单测；页面事件的挂载放在 lifecycle.ts。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { PushFrame } from "@shared/types/PushFrame";
import type { WsTransport } from "@src/transport/ws";

export const INTERNAL_EVENT_PREFIX = "_cogx_";
export const INTERNAL_PING_EVENT = "_cogx_ping";
export const INTERNAL_RELOAD_EVENT = "_cogx_reload";

export interface InternalRuntimeOptions {
  transport: WsTransport;
  isTop: boolean;
  getVisible: () => boolean;
  reloadPage?: () => void;
}

export interface InternalRuntime {
  readyParams(): Record<string, JsonValue>;
  handlePush(frame: PushFrame): boolean;
  reportPageState(): void;
}

// 提取心跳序号；非法载荷返回 null，由调用方忽略。
export function parsePingSeq(data: unknown): number | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  const seq = (data as Record<string, unknown>)["seq"];
  if (typeof seq !== "number" || !Number.isSafeInteger(seq) || seq < 0) {
    return null;
  }
  return seq;
}

export function createInternalRuntime(options: InternalRuntimeOptions): InternalRuntime {
  const { transport, isTop, getVisible } = options;
  const reloadPage =
    options.reloadPage ??
    (() => {
      window.location.reload();
    });

  function readyParams(): Record<string, JsonValue> {
    return { top: isTop, visible: getVisible() };
  }

  // 可见状态或生命周期变化时事件驱动上报，不等下一次心跳。
  function reportPageState(): void {
    if (!isTop) {
      return;
    }
    transport.request("internal.page_state", { visible: getVisible() }).catch(() => {
      // 状态上报是旁路，失败不阻断插件。
    });
  }

  // 返回 true 表示该推送属于内部保留事件，不再分发给插件订阅。
  function handlePush(frame: PushFrame): boolean {
    if (!frame.event.startsWith(INTERNAL_EVENT_PREFIX)) {
      return false;
    }
    if (!isTop) {
      return true;
    }
    if (frame.event === INTERNAL_PING_EVENT) {
      const seq = parsePingSeq(frame.data);
      if (seq !== null) {
        transport
          .request("internal.pong", { seq, visible: getVisible() })
          .catch(() => {
            // 心跳失败由宿主侧判定，脚本侧不重复处理。
          });
      }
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
