// 宿主推送事件中心：每个 HostClient 唯一，所有模块共享同一次 ui-api onPush 订阅。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";

export type HostEventHandler = (event: string, data: JsonValue) => void;

export interface HostEventCenter {
  subscribe(event: string, handler: HostEventHandler): () => void;
  dispose(): void;
}

const centers = new WeakMap<HostClient, HostEventCenter>();

// 取指定客户端的共享事件中心：同一窗口内语言、工具栏、数据仓库共用一次底层订阅。
export function createHostEventCenter(client: HostClient): HostEventCenter {
  const existing = centers.get(client);
  if (existing !== undefined) {
    return existing;
  }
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
    centers.delete(client);
  }

  const center: HostEventCenter = { subscribe, dispose };
  centers.set(client, center);
  return center;
}
