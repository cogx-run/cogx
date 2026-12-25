// 全局设置域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { SettingsResult } from "@cogx/shared/types/SettingsResult";
import type { SettingsSetParams } from "@cogx/shared/types/SettingsSetParams";
import type { HostTransport } from "../transport";

/// 全局设置域 API。
export interface SettingsApi {
  get(): Promise<SettingsResult>;
  set(params: SettingsSetParams): Promise<SettingsResult>;
}

// 创建设置域客户端：每个方法直接转发同名 wire 方法。
export function createSettingsApi(transport: HostTransport): SettingsApi {
  return {
    get: () => transport.request<SettingsResult>("settings.get", {}),
    set: (params: SettingsSetParams) => transport.request<SettingsResult>("settings.set", params),
  };
}
