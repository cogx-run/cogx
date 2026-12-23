// 宿主界面域 API：语言查询/设置、原生文案下发与开发者工具。

import type { UiLabels } from "@cogx/shared/types/UiLabels";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/host-api/transport";
import type { UiApi } from "@cogx/host-api/host-types";
import type { LanguageResult } from "@cogx/host-api/host-wire";

// 创建界面域客户端：方法名与 wire 的 ui.* 一一对应。
export function createUiApi(transport: HostTransport): UiApi {
  return {
    async getLanguage(): Promise<UiLanguage | null> {
      const result = await transport.request<LanguageResult>("ui.get_language", {});
      return result.language;
    },

    async setLanguage(language: UiLanguage): Promise<UiLanguage> {
      const result = await transport.request<{ language: UiLanguage }>("ui.set_language", {
        language,
      });
      return result.language;
    },

    async setLabels(labels: UiLabels): Promise<void> {
      const request: { [key: string]: JsonValue } = { ...labels };
      await transport.request("ui.set_labels", request);
    },

    async openDevtools(windowLabel: string): Promise<void> {
      await transport.request("ui.open_devtools", { window_label: windowLabel });
    },
  };
}
