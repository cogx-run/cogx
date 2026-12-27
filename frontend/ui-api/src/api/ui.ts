// 宿主界面域 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { LanguageResult } from "@cogx/shared/types/LanguageResult";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { UiDetailParams } from "@cogx/shared/types/UiDetailParams";
import type { UiDetailView } from "@cogx/shared/types/UiDetailView";
import type { UiDevtoolsOpenParams } from "@cogx/shared/types/UiDevtoolsOpenParams";
import type { UiLanguageSetParams } from "@cogx/shared/types/UiLanguageSetParams";
import type { UiListParams } from "@cogx/shared/types/UiListParams";
import type { UiListResult } from "@cogx/shared/types/UiListResult";
import type { UiSetParams } from "@cogx/shared/types/UiSetParams";
import type { HostTransport } from "../transport";

/// 宿主界面语言子域 API。
export interface UiLanguageApi {
  get(): Promise<LanguageResult>;
  set(params: UiLanguageSetParams): Promise<LanguageResult>;
}

/// 宿主开发者工具子域 API。
export interface UiDevtoolsApi {
  open(params?: UiDevtoolsOpenParams): Promise<OkResult>;
}

/// 宿主界面域 API。
export interface UiApi {
  language: UiLanguageApi;
  devtools: UiDevtoolsApi;
  list(params?: UiListParams): Promise<UiListResult>;
  detail(params: UiDetailParams): Promise<UiDetailView>;
  set(params: UiSetParams): Promise<OkResult>;
}

// 创建界面域客户端：language / devtools 子命名空间与 UI 包管理。
export function createUiApi(transport: HostTransport): UiApi {
  return {
    language: {
      get: () => transport.request<LanguageResult>("ui.language.get", {}),
      set: (params: UiLanguageSetParams) =>
        transport.request<LanguageResult>("ui.language.set", params),
    },
    devtools: {
      open: (params: UiDevtoolsOpenParams = {}) =>
        transport.request<OkResult>("ui.devtools.open", params),
    },
    list: (params?: UiListParams) => transport.request<UiListResult>("ui.list", params ?? {}),
    detail: (params: UiDetailParams) => transport.request<UiDetailView>("ui.detail", params),
    set: (params: UiSetParams) => transport.request<OkResult>("ui.set", params),
  };
}
