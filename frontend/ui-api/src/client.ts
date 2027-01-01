// 宿主前端客户端装配：读取引导数据、启动 WS 传输，并暴露强类型 API 与类型化推送订阅。

import { HOST_PUSH_EVENTS } from "@cogx/shared/types/events";
import { readHostBootstrap } from "./bootstrap";
import { createHostApi } from "./host";
import type { HostApi } from "./host";
import type { HostEventMap } from "@cogx/shared/types/host_events";
import type { HostPushMap } from "./host-events";
import { createHostTransport } from "./transport";

/// 宿主推送事件名联合类型。
export type HostPushEvent = keyof HostPushMap;

/// 无入参事件的 emit 调用参数：无参事件省略 data，其余事件必须传对象。
export type EmitArgs<Data> = [Data] extends [void] ? [] : [data: Data];

/// 宿主客户端可选配置：请求超时可由窗口按需覆盖。
export interface HostClientOptions {
  /// 默认请求超时毫秒；缺省使用共享客户端默认值。
  request_timeout_ms?: number;
}

/// 宿主客户端对外句柄：业务通过 api 调方法，通过 onOpen / onPush 订阅连接与推送。
export interface HostClient {
  readonly api: HostApi;
  /// 以事件方式调用宿主：事件名、入参与返回值均由生成的事件映射约束。
  emit<Event extends keyof HostEventMap>(
    event: Event,
    ...args: EmitArgs<HostEventMap[Event]["data"]>
  ): Promise<HostEventMap[Event]["result"]>;
  /// 按事件名订阅宿主推送，与 `onPush` 等价，返回取消订阅函数。
  on<Event extends HostPushEvent>(
    event: Event,
    handler: (data: HostPushMap[Event]) => void,
  ): () => void;
  /// 注册 WS 连接建立或重连成功后的回调，返回取消注册函数。
  onOpen(handler: () => void): () => void;
  /// 订阅指定宿主推送事件，返回取消订阅函数；同一事件可注册多个处理器。
  onPush<Event extends HostPushEvent>(
    event: Event,
    handler: (data: HostPushMap[Event]) => void,
  ): () => void;
  /// 停止重连、关闭连接并拒绝在途请求。
  dispose(): void;
}

const KNOWN_EVENTS = new Set<string>(HOST_PUSH_EVENTS);

// 从页面注入的引导数据创建并启动宿主客户端；数据缺失时返回 null。
export function createHostClient(options: HostClientOptions = {}): HostClient | null {
  const bootstrap = readHostBootstrap();
  if (bootstrap === null) {
    console.error("[cogx] host bootstrap missing or invalid");
    return null;
  }
  const transport = createHostTransport({
    token: bootstrap.token,
    ws_url: bootstrap.ws_url,
    request_timeout_ms: options.request_timeout_ms,
  });
  const api = createHostApi(transport);
  const handlers = new Map<HostPushEvent, Set<(data: unknown) => void>>();

  transport.setPushHandler((frame) => {
    if (!KNOWN_EVENTS.has(frame.event)) {
      return;
    }
    const event = frame.event as HostPushEvent;
    const listeners = handlers.get(event);
    if (listeners === undefined) {
      return;
    }
    for (const listener of Array.from(listeners)) {
      try {
        listener(frame.data);
      } catch (error) {
        console.error("[cogx] host push handler failed", event, error);
      }
    }
  });
  transport.start();

  function on<Event extends HostPushEvent>(
    event: Event,
    handler: (data: HostPushMap[Event]) => void,
  ): () => void {
    let listeners = handlers.get(event);
    if (listeners === undefined) {
      listeners = new Set();
      handlers.set(event, listeners);
    }
    const wrapped = handler as (data: unknown) => void;
    listeners.add(wrapped);
    return () => {
      const current = handlers.get(event);
      if (current === undefined) {
        return;
      }
      current.delete(wrapped);
      if (current.size === 0) {
        handlers.delete(event);
      }
    };
  }

  return {
    api,
    async emit<Event extends keyof HostEventMap>(
      event: Event,
      ...args: EmitArgs<HostEventMap[Event]["data"]>
    ): Promise<HostEventMap[Event]["result"]> {
      const data = (args[0] as object | undefined) ?? {};
      return transport.request(event, data as HostEventMap[Event]["data"]);
    },
    on,
    onOpen(handler: () => void): () => void {
      return transport.addOnOpen(handler);
    },
    onPush: on,
    dispose(): void {
      handlers.clear();
      transport.dispose();
    },
  };
}
