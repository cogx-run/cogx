// 日志域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { LogCleanupParams } from "@cogx/shared/types/LogCleanupParams";
import type { LogCleanupResult } from "@cogx/shared/types/LogCleanupResult";
import type { LogExportParams } from "@cogx/shared/types/LogExportParams";
import type { LogExportResult } from "@cogx/shared/types/LogExportResult";
import type { LogFilterOptionsResult } from "@cogx/shared/types/LogFilterOptionsResult";
import type { LogListParams } from "@cogx/shared/types/LogListParams";
import type { LogQueryResult } from "@cogx/shared/types/LogQueryResult";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { HostTransport } from "../transport";

/// 日志域 API。
export interface LogApi {
  list(params?: LogListParams): Promise<LogQueryResult>;
  filters(): Promise<LogFilterOptionsResult>;
  export(params?: LogExportParams): Promise<LogExportResult>;
  open_dir(): Promise<OkResult>;
  open_export_dir(): Promise<OkResult>;
  cleanup(params?: LogCleanupParams): Promise<LogCleanupResult>;
}

// 创建日志域客户端：每个方法直接转发同名 wire 方法。
export function createLogApi(transport: HostTransport): LogApi {
  return {
    list: (params: LogListParams = {}) => transport.request<LogQueryResult>("log.list", params),
    filters: () => transport.request<LogFilterOptionsResult>("log.filters", {}),
    export: (params: LogExportParams = {}) =>
      transport.request<LogExportResult>("log.export", params),
    open_dir: () => transport.request<OkResult>("log.open_dir", {}),
    open_export_dir: () => transport.request<OkResult>("log.open_export_dir", {}),
    cleanup: (params: LogCleanupParams = {}) =>
      transport.request<LogCleanupResult>("log.cleanup", params),
  };
}
