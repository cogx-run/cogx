// 宿主界面域 API：语言查询/设置、原生文案下发、开发者工具与 UI 包管理。

import type { UiLabels } from "@cogx/shared/types/UiLabels";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { UiView } from "@cogx/shared/types/UiView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { UiApi, UiDetailResult } from "@cogx/ui-api/host-types";
import type { LanguageResult, UiDetailResult as UiDetailWireResult } from "@cogx/ui-api/host-wire";

// 创建界面域客户端：方法名与 wire 的 ui.* 一一对应。
export function createUiApi(transport: HostTransport): UiApi {
  return {
    language: {
      async get(): Promise<UiLanguage | null> {
        const result = await transport.request<LanguageResult>("ui.language.get", {});
        return result.language;
      },

      async set(language: UiLanguage): Promise<UiLanguage> {
        const result = await transport.request<{ language: UiLanguage }>("ui.language.set", {
          language,
        });
        return result.language;
      },
    },

    labels: {
      async set(labels: UiLabels): Promise<void> {
        const request: { [key: string]: JsonValue } = { ...labels };
        await transport.request("ui.labels.set", request);
      },
    },

    devtools: {
      async open(windowLabel: string): Promise<void> {
        await transport.request("ui.devtools.open", { window_label: windowLabel });
      },
    },

    async list(): Promise<UiView[]> {
      const result = await transport.request<{ uis: UiView[] }>("ui.list", {});
      return result.uis;
    },

    async detail(uiId: string): Promise<UiDetailResult> {
      const result = await transport.request<UiDetailWireResult>("ui.detail", {
        ui_id: uiId,
      });
      return { ui: result.ui, readme: result.readme };
    },

    async set(uiId: string): Promise<void> {
      await transport.request("ui.set", { ui_id: uiId });
    },
  };
}
