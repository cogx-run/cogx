// 数据管理域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { DataClearSiteDataResult } from "@cogx/shared/types/DataClearSiteDataResult";
import type { DataCleanupResult } from "@cogx/shared/types/DataCleanupResult";
import type { DataReportParams } from "@cogx/shared/types/DataReportParams";
import type { DataReportResult } from "@cogx/shared/types/DataReportResult";
import type { DataResidualsParams } from "@cogx/shared/types/DataResidualsParams";
import type { DataResidualsResult } from "@cogx/shared/types/DataResidualsResult";
import type { PluginScopedParams } from "@cogx/shared/types/PluginScopedParams";
import type { WorkspaceCleanupParams } from "@cogx/shared/types/WorkspaceCleanupParams";
import type { HostTransport } from "../transport";

/// 数据管理域 API：方法名与 wire 的 data.* 一一对应。
export interface DataApi {
  report(params: DataReportParams): Promise<DataReportResult>;
  residuals(params: DataResidualsParams): Promise<DataResidualsResult>;
  cleanup(params: WorkspaceCleanupParams): Promise<DataCleanupResult>;
  clear_site_data(params: PluginScopedParams): Promise<DataClearSiteDataResult>;
}

// 创建数据管理域客户端：每个方法直接转发同名 wire 方法。
export function createDataApi(transport: HostTransport): DataApi {
  return {
    report: (params: DataReportParams) =>
      transport.request<DataReportResult>("data.report", params),
    residuals: (params: DataResidualsParams) =>
      transport.request<DataResidualsResult>("data.residuals", params),
    cleanup: (params: WorkspaceCleanupParams) =>
      transport.request<DataCleanupResult>("data.cleanup", params),
    clear_site_data: (params: PluginScopedParams) =>
      transport.request<DataClearSiteDataResult>("data.clear_site_data", params),
  };
}
