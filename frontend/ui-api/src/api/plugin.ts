// 插件域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PluginCloneParams } from "@cogx/shared/types/PluginCloneParams";
import type { PluginConfigResult } from "@cogx/shared/types/PluginConfigResult";
import type { PluginConfigSetParams } from "@cogx/shared/types/PluginConfigSetParams";
import type { PluginDetailView } from "@cogx/shared/types/PluginDetailView";
import type { PluginImportClipboardParams } from "@cogx/shared/types/PluginImportClipboardParams";
import type { PluginImportClipboardResult } from "@cogx/shared/types/PluginImportClipboardResult";
import type { PluginImportCommitParams } from "@cogx/shared/types/PluginImportCommitParams";
import type { PluginImportCommitResult } from "@cogx/shared/types/PluginImportCommitResult";
import type { PluginImportFromPathsParams } from "@cogx/shared/types/PluginImportFromPathsParams";
import type { PluginImportFromPathsResult } from "@cogx/shared/types/PluginImportFromPathsResult";
import type { PluginImportPrepareParams } from "@cogx/shared/types/PluginImportPrepareParams";
import type { PluginImportPrepareResult } from "@cogx/shared/types/PluginImportPrepareResult";
import type { PluginListResult } from "@cogx/shared/types/PluginListResult";
import type { PluginResult } from "@cogx/shared/types/PluginResult";
import type { PluginRuntimeListResult } from "@cogx/shared/types/PluginRuntimeListResult";
import type { PluginRuntimeResult } from "@cogx/shared/types/PluginRuntimeResult";
import type { PluginRuntimeWindowDevtoolsParams } from "@cogx/shared/types/PluginRuntimeWindowDevtoolsParams";
import type { PluginRuntimeWindowModeParams } from "@cogx/shared/types/PluginRuntimeWindowModeParams";
import type { PluginScopedParams } from "@cogx/shared/types/PluginScopedParams";
import type { PluginUpdateParams } from "@cogx/shared/types/PluginUpdateParams";
import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { PluginApi } from "../host-types";
import type { HostTransport } from "../transport";

// 创建插件域客户端：含 config / import / runtime 子命名空间。
export function createPluginApi(transport: HostTransport): PluginApi {
  return {
    list: (params: WorkspaceIdParams) => transport.request<PluginListResult>("plugin.list", params),
    detail: (params: PluginScopedParams) =>
      transport.request<PluginDetailView>("plugin.detail", params),
    set: (params: PluginUpdateParams) => transport.request<PluginResult>("plugin.set", params),
    config: {
      get: (params: PluginScopedParams) =>
        transport.request<PluginConfigResult>("plugin.config.get", params),
      set: (params: PluginConfigSetParams) =>
        transport.request<PluginConfigResult>("plugin.config.set", params),
    },
    open: (params: PluginScopedParams) => transport.request<OkResult>("plugin.open", params),
    close: (params: PluginScopedParams) => transport.request<OkResult>("plugin.close", params),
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
      clipboard: (params: PluginImportClipboardParams) =>
        transport.request<PluginImportClipboardResult>("plugin.import.clipboard", params),
      from_paths: (params: PluginImportFromPathsParams) =>
        transport.request<PluginImportFromPathsResult>("plugin.import.from_paths", params),
    },
    runtime: {
      list: (params: WorkspaceIdParams) =>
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
  };
}
