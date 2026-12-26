// 控制中心全局事件中心：唯一订阅 ui-api 推送，按事件类型分发给页面与全局状态处理。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";

export type HostEventHandler = (event: string, data: JsonValue) => void;

export interface HostEventCenter {
  subscribe(event: string, handler: HostEventHandler): () => void;
  subscribeAll(handler: HostEventHandler): () => void;
  dispose(): void;
}

// 创建事件中心：所有页面共享同一个底层 onPush 订阅，避免重复注册与遗漏清理。
export function createHostEventCenter(client: HostClient): HostEventCenter {
  const byEvent = new Map<string, Set<HostEventHandler>>();
  const allHandlers = new Set<HostEventHandler>();

  function emit(event: string, data: JsonValue): void {
    for (const handler of allHandlers) {
      handler(event, data);
    }
    const handlers = byEvent.get(event);
    if (handlers === undefined) {
      return;
    }
    for (const handler of handlers) {
      handler(event, data);
    }
  }

  const unsubscribe = client.api.onPush((event, data) => {
    emit(event, data);
  });

  function subscribe(event: string, handler: HostEventHandler): () => void {
    let handlers = byEvent.get(event);
    if (handlers === undefined) {
      handlers = new Set();
      byEvent.set(event, handlers);
    }
    handlers.add(handler);
    return () => {
      handlers.delete(handler);
      if (handlers.size === 0) {
        byEvent.delete(event);
      }
    };
  }

  function subscribeAll(handler: HostEventHandler): () => void {
    allHandlers.add(handler);
    return () => {
      allHandlers.delete(handler);
    };
  }

  function dispose(): void {
    unsubscribe();
    byEvent.clear();
    allHandlers.clear();
  }

  return { subscribe, subscribeAll, dispose };
}
