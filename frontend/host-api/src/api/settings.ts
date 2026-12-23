// 全局设置域宿主 API：读取与合并更新启动、退出偏好及网络代理。

import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/host-api/transport";
import type { SettingsApi, SettingsPatch } from "@cogx/host-api/host-types";
import type { SettingsResult } from "@cogx/host-api/host-wire";

// 创建设置域客户端：方法名与 wire 的 settings.* 一一对应。
export function createSettingsApi(transport: HostTransport): SettingsApi {
  return {
    async get(): Promise<GlobalSettings> {
      const result = await transport.request<SettingsResult>("settings.get", {});
      return result.settings;
    },

    async set(patch: SettingsPatch): Promise<GlobalSettings> {
      const request: { [key: string]: JsonValue } = {};
      if (patch.startup_mode !== undefined) {
        request["startup_mode"] = patch.startup_mode;
      }
      if (patch.batch_startup_enabled !== undefined) {
        request["batch_startup_enabled"] = patch.batch_startup_enabled;
      }
      if (patch.exit_mode !== undefined) {
        request["exit_mode"] = patch.exit_mode;
      }
      if (patch.network_proxy !== undefined) {
        request["network_proxy"] = patch.network_proxy;
      }
      const result = await transport.request<SettingsResult>("settings.set", request);
      return result.settings;
    },
  };
}
