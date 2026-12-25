// 主题域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { ThemeCloneParams } from "@cogx/shared/types/ThemeCloneParams";
import type { ThemeDeleteParams } from "@cogx/shared/types/ThemeDeleteParams";
import type { ThemeDetailParams } from "@cogx/shared/types/ThemeDetailParams";
import type { ThemeDetailView } from "@cogx/shared/types/ThemeDetailView";
import type { ThemeListParams } from "@cogx/shared/types/ThemeListParams";
import type { ThemeListResult } from "@cogx/shared/types/ThemeListResult";
import type { ThemeResult } from "@cogx/shared/types/ThemeResult";
import type { ThemeScheduleGetParams } from "@cogx/shared/types/ThemeScheduleGetParams";
import type { ThemeScheduleResult } from "@cogx/shared/types/ThemeScheduleResult";
import type { ThemeScheduleSetParams } from "@cogx/shared/types/ThemeScheduleSetParams";
import type { ThemeSetParams } from "@cogx/shared/types/ThemeSetParams";
import type { ThemeApi } from "../host-types";
import type { HostTransport } from "../transport";

// 创建主题域客户端：每个方法直接转发同名 wire 方法。
export function createThemeApi(transport: HostTransport): ThemeApi {
  return {
    list: (params: ThemeListParams = {}) =>
      transport.request<ThemeListResult>("theme.list", params),
    detail: (params: ThemeDetailParams) =>
      transport.request<ThemeDetailView>("theme.detail", params),
    set: (params: ThemeSetParams) => transport.request<OkResult>("theme.set", params),
    schedule: {
      get: (params: ThemeScheduleGetParams = {}) =>
        transport.request<ThemeScheduleResult>("theme.schedule.get", params),
      set: (params: ThemeScheduleSetParams) =>
        transport.request<ThemeScheduleResult>("theme.schedule.set", params),
    },
    clone: (params: ThemeCloneParams) => transport.request<ThemeResult>("theme.clone", params),
    delete: (params: ThemeDeleteParams) => transport.request<OkResult>("theme.delete", params),
  };
}
