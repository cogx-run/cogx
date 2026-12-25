// 宿主 API 客户端测试辅助：记录请求参数的假传输层与推送触发器。

import type { HostMethod } from "@cogx/shared/types/methods";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { HostTransport } from "./transport";

/// 单次请求记录：wire 方法名与参数对象。
export interface RecordedCall {
  method: HostMethod;
  params: object;
}

// 构造记录请求参数的假传输层。
export function createFakeTransport(responder: (method: HostMethod, params: object) => unknown): {
  transport: HostTransport;
  calls: RecordedCall[];
  emitPush: (frame: PushFrame) => void;
} {
  const calls: RecordedCall[] = [];
  let pushHandler: ((frame: PushFrame) => void) | null = null;
  const transport: HostTransport = {
    token: "test-token",
    start() {},
    dispose() {},
    async request<T = unknown>(method: HostMethod, params: object): Promise<T> {
      calls.push({ method, params });
      return responder(method, params) as T;
    },
    addOnOpen() {},
    setPushHandler(handler) {
      pushHandler = handler;
    },
  };
  return {
    transport,
    calls,
    emitPush: (frame) => {
      if (pushHandler !== null) {
        pushHandler(frame);
      }
    },
  };
}
