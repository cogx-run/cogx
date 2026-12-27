// 宿主推送事件中心：每个窗口只订阅一次 ui-api 推送，再按事件名分发给数据仓库与页面。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";

export type HostEventHandler = (event: string, data: JsonValue) => void;

export interface HostEventCenter {
  subscribe(event: string, handler: HostEventHandler): () => void;
  dispose(): void;
}

// 创建事件中心：所有模块共享同一个底层 onPush 订阅，避免重复注册与遗漏清理。
export function createHostEventCenter(client: HostClient): HostEventCenter {
  const byEvent = new Map<string, Set<HostEventHandler>>();

  function emit(event: string, data: JsonValue): void {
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

  function dispose(): void {
    unsubscribe();
    byEvent.clear();
  }

  return { subscribe, dispose };
}
