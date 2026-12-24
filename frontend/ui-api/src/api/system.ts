// 系统接入域宿主 API：开机自启开关。

import type { HostTransport } from "@cogx/ui-api/transport";
import type { SystemApi } from "@cogx/ui-api/host-types";
import type { AutostartResult } from "@cogx/ui-api/host-wire";

// 创建系统接入域客户端：system.autostart.* 子命名空间。
export function createSystemApi(transport: HostTransport): SystemApi {
  return {
    autostart: {
      async get(): Promise<boolean> {
        const result = await transport.request<AutostartResult>("system.autostart.get", {});
        return result.enabled;
      },

      async set(enabled: boolean): Promise<boolean> {
        const result = await transport.request<AutostartResult>("system.autostart.set", {
          enabled,
        });
        return result.enabled;
      },
    },
  };
}
