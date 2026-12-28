// 插件域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PluginCloneParams } from "@cogx/shared/types/PluginCloneParams";
import type { PluginConfigResult } from "@cogx/shared/types/PluginConfigResult";
import type { PluginConfigSetParams } from "@cogx/shared/types/PluginConfigSetParams";
import type { PluginDetailView } from "@cogx/shared/types/PluginDetailView";
import type { PluginImportClipboardResult } from "@cogx/shared/types/PluginImportClipboardResult";
import type { PluginImportCommitParams } from "@cogx/shared/types/PluginImportCommitParams";
import type { PluginImportCommitResult } from "@cogx/shared/types/PluginImportCommitResult";
import type { PluginImportFromPathsParams } from "@cogx/shared/types/PluginImportFromPathsParams";
import type { PluginImportFromPathsResult } from "@cogx/shared/types/PluginImportFromPathsResult";
import type { PluginImportPrepareParams } from "@cogx/shared/types/PluginImportPrepareParams";
import type { PluginImportPrepareResult } from "@cogx/shared/types/PluginImportPrepareResult";
import type { PluginListParams } from "@cogx/shared/types/PluginListParams";
import type { PluginListResult } from "@cogx/shared/types/PluginListResult";
import type { PluginOpenParams } from "@cogx/shared/types/PluginOpenParams";
import type { PluginResult } from "@cogx/shared/types/PluginResult";
import type { PluginRuntimeListParams } from "@cogx/shared/types/PluginRuntimeListParams";
import type { PluginRuntimeListResult } from "@cogx/shared/types/PluginRuntimeListResult";
import type { PluginRuntimeResult } from "@cogx/shared/types/PluginRuntimeResult";
import type { PluginRuntimeWindowDevtoolsParams } from "@cogx/shared/types/PluginRuntimeWindowDevtoolsParams";
import type { PluginRuntimeWindowModeParams } from "@cogx/shared/types/PluginRuntimeWindowModeParams";
import type { PluginScopedParams } from "@cogx/shared/types/PluginScopedParams";
import type { PluginSoloAppearanceResult } from "@cogx/shared/types/PluginSoloAppearanceResult";
import type { PluginUpdateParams } from "@cogx/shared/types/PluginUpdateParams";
import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { HostTransport } from "../transport";

/// 插件配置子域 API。
export interface PluginConfigApi {
  get(params: PluginScopedParams): Promise<PluginConfigResult>;
  set(params: PluginConfigSetParams): Promise<PluginConfigResult>;
}

/// 插件导入子域 API。
export interface PluginImportApi {
  prepare(params: PluginImportPrepareParams): Promise<PluginImportPrepareResult>;
  commit(params: PluginImportCommitParams): Promise<PluginImportCommitResult>;
  from_paths(params: PluginImportFromPathsParams): Promise<PluginImportFromPathsResult>;
  clipboard(): Promise<PluginImportClipboardResult>;
}

/// 插件运行窗口子域 API。
export interface PluginRuntimeWindowApi {
  set(params: PluginWindowUpdateParams): Promise<PluginRuntimeResult>;
  switch_mode(params: PluginRuntimeWindowModeParams): Promise<OkResult>;
  center(params: PluginScopedParams): Promise<PluginRuntimeResult>;
  devtools(params: PluginRuntimeWindowDevtoolsParams): Promise<PluginRuntimeResult>;
}

/// 插件运行实例子域 API。
export interface PluginRuntimeApi {
  list(params: PluginRuntimeListParams): Promise<PluginRuntimeListResult>;
  window: PluginRuntimeWindowApi;
}

/// 插件 Solo 窗口外观子域 API：运行与否均可读写。
export interface PluginAppearanceApi {
  get(params: PluginScopedParams): Promise<PluginSoloAppearanceResult>;
  set(params: PluginWindowUpdateParams): Promise<PluginSoloAppearanceResult>;
}

/// 插件域 API：方法名与 wire 的 plugin.* 一一对应。
export interface PluginApi {
  list(params: PluginListParams): Promise<PluginListResult>;
  detail(params: PluginScopedParams): Promise<PluginDetailView>;
  set(params: PluginUpdateParams): Promise<PluginResult>;
  config: PluginConfigApi;
  open(params: PluginOpenParams): Promise<OkResult>;
  close(params: PluginScopedParams): Promise<OkResult>;
  restart(params: PluginScopedParams): Promise<PluginResult>;
  delete(params: PluginScopedParams): Promise<RemovedResult>;
  clone(params: PluginCloneParams): Promise<PluginResult>;
  open_source_dir(params: PluginScopedParams): Promise<OkResult>;
  import: PluginImportApi;
  runtime: PluginRuntimeApi;
  appearance: PluginAppearanceApi;
}

// 创建插件域客户端：含 config / import / runtime 子命名空间。
export function createPluginApi(transport: HostTransport): PluginApi {
  return {
    list: (params: PluginListParams) => transport.request<PluginListResult>("plugin.list", params),
    detail: (params: PluginScopedParams) =>
      transport.request<PluginDetailView>("plugin.detail", params),
    set: (params: PluginUpdateParams) => transport.request<PluginResult>("plugin.set", params),
    config: {
      get: (params: PluginScopedParams) =>
        transport.request<PluginConfigResult>("plugin.config.get", params),
      set: (params: PluginConfigSetParams) =>
        transport.request<PluginConfigResult>("plugin.config.set", params),
    },
    open: (params: PluginOpenParams) => transport.request<OkResult>("plugin.open", params),
    close: (params: PluginScopedParams) => transport.request<OkResult>("plugin.close", params),
    restart: (params: PluginScopedParams) =>
      transport.request<PluginResult>("plugin.restart", params),
    delete: (params: PluginScopedParams) =>
      transport.request<RemovedResult>("plugin.delete", params),
    clone: (params: PluginCloneParams) => transport.request<PluginResult>("plugin.clone", params),
    open_source_dir: (params: PluginScopedParams) =>
      transport.request<OkResult>("plugin.open_source_dir", params),
    import: {
      prepare: (params: PluginImportPrepareParams) =>
        transport.request<PluginImportPrepareResult>("plugin.import.prepare", params),
      commit: (params: PluginImportCommitParams) =>
        transport.request<PluginImportCommitResult>("plugin.import.commit", params),
      from_paths: (params: PluginImportFromPathsParams) =>
        transport.request<PluginImportFromPathsResult>("plugin.import.from_paths", params),
      clipboard: () =>
        transport.request<PluginImportClipboardResult>("plugin.import.clipboard", {}),
    },
    runtime: {
      list: (params: PluginRuntimeListParams) =>
        transport.request<PluginRuntimeListResult>("plugin.runtime.list", params),
      window: {
        set: (params: PluginWindowUpdateParams) =>
          transport.request<PluginRuntimeResult>("plugin.runtime.window.set", params),
        switch_mode: (params: PluginRuntimeWindowModeParams) =>
          transport.request<OkResult>("plugin.runtime.window.switch_mode", params),
        center: (params: PluginScopedParams) =>
          transport.request<PluginRuntimeResult>("plugin.runtime.window.center", params),
        devtools: (params: PluginRuntimeWindowDevtoolsParams) =>
          transport.request<PluginRuntimeResult>("plugin.runtime.window.devtools", params),
      },
    },
    appearance: {
      get: (params: PluginScopedParams) =>
        transport.request<PluginSoloAppearanceResult>("plugin.appearance.get", params),
      set: (params: PluginWindowUpdateParams) =>
        transport.request<PluginSoloAppearanceResult>("plugin.appearance.set", params),
    },
  };
}
