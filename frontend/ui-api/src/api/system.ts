// 系统接入域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { AutostartResult } from "@cogx/shared/types/AutostartResult";
import type { SystemAutostartSetParams } from "@cogx/shared/types/SystemAutostartSetParams";
import type { SystemApi } from "../host-types";
import type { HostTransport } from "../transport";

// 创建系统接入域客户端：system.autostart.* 子命名空间。
export function createSystemApi(transport: HostTransport): SystemApi {
  return {
    autostart: {
      get: () => transport.request<AutostartResult>("system.autostart.get", {}),
      set: (params: SystemAutostartSetParams) =>
        transport.request<AutostartResult>("system.autostart.set", params),
    },
  };
}
