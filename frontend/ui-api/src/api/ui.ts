// 宿主界面域 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { LanguageResult } from "@cogx/shared/types/LanguageResult";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { UiDetailParams } from "@cogx/shared/types/UiDetailParams";
import type { UiDetailView } from "@cogx/shared/types/UiDetailView";
import type { UiDevtoolsOpenParams } from "@cogx/shared/types/UiDevtoolsOpenParams";
import type { UiLanguageSetParams } from "@cogx/shared/types/UiLanguageSetParams";
import type { UiListResult } from "@cogx/shared/types/UiListResult";
import type { UiSetParams } from "@cogx/shared/types/UiSetParams";
import type { UiApi } from "../host-types";
import type { HostTransport } from "../transport";

// 创建界面域客户端：language / devtools 子命名空间与 UI 包管理。
export function createUiApi(transport: HostTransport): UiApi {
  return {
    language: {
      get: () => transport.request<LanguageResult>("ui.language.get", {}),
      set: (params: UiLanguageSetParams) =>
        transport.request<LanguageResult>("ui.language.set", params),
    },
    devtools: {
      open: (params: UiDevtoolsOpenParams) =>
        transport.request<OkResult>("ui.devtools.open", params),
    },
    list: () => transport.request<UiListResult>("ui.list", {}),
    detail: (params: UiDetailParams) => transport.request<UiDetailView>("ui.detail", params),
    set: (params: UiSetParams) => transport.request<OkResult>("ui.set", params),
  };
}
