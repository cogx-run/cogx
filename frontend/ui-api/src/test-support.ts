// 宿主 API 客户端测试辅助：记录请求参数的假传输层与推送触发器。

import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { HostMethodMap } from "./host-method-map";
import type { MethodArgs } from "./routes";
import type { HostTransport } from "./transport";

/// 单次请求记录：wire 方法名与参数对象。
export interface RecordedCall {
  method: keyof HostMethodMap;
  params: object;
}

// 构造记录请求参数的假传输层。
export function createFakeTransport(
  responder: (method: keyof HostMethodMap, params: object) => unknown,
): {
  transport: HostTransport;
  calls: RecordedCall[];
  emitPush: (frame: PushFrame) => void;
} {
  const calls: RecordedCall[] = [];
  let pushHandler: ((frame: PushFrame) => void) | null = null;

  async function request<Method extends keyof HostMethodMap>(
    method: Method,
    ...args: MethodArgs<HostMethodMap[Method]["data"]>
  ): Promise<HostMethodMap[Method]["result"]> {
    const params = (args[0] as object | undefined) ?? {};
    calls.push({ method, params });
    return responder(method, params) as HostMethodMap[Method]["result"];
  }

  const transport: HostTransport = {
    token: "test-token",
    start() {},
    dispose() {},
    request,
    addOnOpen() {
      return () => {};
    },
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
