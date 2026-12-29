// 宿主前端 WS 传输适配器：连接与帧处理复用 shared/protocol 的共享 WS 客户端。

import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createWsClient } from "@cogx/shared/protocol/ws-client";
import { createHostError } from "./error";
import type { HostMethodMap } from "./host-method-map";
import type { MethodArgs } from "./routes";

/// 宿主 WS 传输配置：令牌、WS 地址与默认请求超时。
export interface HostTransportOptions {
  /// 当前宿主窗口令牌。
  token: string;
  /// 本地 WS 服务地址。
  ws_url: string;
  /// 默认请求超时毫秒；缺省使用共享客户端默认值。
  request_timeout_ms?: number;
}

/// 宿主传输接口：请求/响应 JSON 头与字节帧收发，由共用 WS 实现。
export interface HostTransport {
  /// 当前宿主窗口令牌；文件上传端点复用同一令牌。
  readonly token: string;
  /// 发起连接，断线后自动重连。
  start(): void;
  /// 停止重连、关闭连接并拒绝在途请求。
  dispose(): void;
  /// 发送一次请求并按方法映射推导入参与返回类型。
  request<Method extends keyof HostMethodMap>(
    method: Method,
    ...args: MethodArgs<HostMethodMap[Method]["params"]>
  ): Promise<HostMethodMap[Method]["result"]>;
  /// 注册连接建立后的回调。
  addOnOpen(callback: () => void): void;
  /// 注册宿主推送帧处理函数。
  setPushHandler(handler: (frame: PushFrame) => void): void;
}

// 创建一条宿主 WS 传输实例；令牌只保存在闭包里。
export function createHostTransport(options: HostTransportOptions): HostTransport {
  const client = createWsClient({
    token: options.token,
    ws_url: options.ws_url,
    request_timeout_ms: options.request_timeout_ms,
    createError: (code, message) => createHostError(code, message),
  });

  async function request<Method extends keyof HostMethodMap>(
    method: Method,
    ...args: MethodArgs<HostMethodMap[Method]["params"]>
  ): Promise<HostMethodMap[Method]["result"]> {
    const params = (args[0] as object | undefined) ?? {};
    const outcome = await client.request(method, params as JsonValue);
    return outcome.result as HostMethodMap[Method]["result"];
  }

  return {
    token: options.token,
    start: () => client.start(),
    dispose: () => client.dispose(),
    request,
    addOnOpen: (callback) => client.addOnOpen(callback),
    setPushHandler: (handler) => client.setPushHandler((frame) => handler(frame)),
  };
}
