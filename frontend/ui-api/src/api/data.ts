// 数据管理域宿主 API：占用报告、残留扫描、清理与 Weblet 站点数据清除。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { ResidualReportView } from "@cogx/shared/types/ResidualReportView";
import type { WorkspaceCleanupTarget } from "@cogx/shared/types/WorkspaceCleanupTarget";
import type { WorkspaceDataView } from "@cogx/shared/types/WorkspaceDataView";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { DataApi, DataReportOptions } from "@cogx/ui-api/host-types";
import type {
  ResidualReportResult,
  SiteDataClearResult,
  WorkspaceCleanupResult,
  WorkspaceDataReportResult,
} from "@cogx/ui-api/host-wire";

// 创建数据管理域客户端：方法名与 wire 的 data.* 一一对应。
export function createDataApi(transport: HostTransport): DataApi {
  return {
    async report(workspaceId: string, options?: DataReportOptions): Promise<WorkspaceDataView> {
      const params: { [key: string]: JsonValue } = { workspace_id: workspaceId };
      if (options?.recordUsage === true) {
        params["record_usage"] = true;
      }
      const result = await transport.request<WorkspaceDataReportResult>("data.report", params);
      return result.report;
    },

    async residuals(workspaceId: string): Promise<ResidualReportView> {
      const result = await transport.request<ResidualReportResult>("data.residuals", {
        workspace_id: workspaceId,
      });
      return result.report;
    },

    async cleanup(
      workspaceId: string,
      target: WorkspaceCleanupTarget,
      pluginId?: string,
    ): Promise<WorkspaceCleanupResult> {
      const params: { [key: string]: JsonValue } = {
        workspace_id: workspaceId,
        target,
      };
      if (pluginId !== undefined) {
        params["plugin_id"] = pluginId;
      }
      return transport.request<WorkspaceCleanupResult>("data.cleanup", params);
    },

    async clearSiteData(workspaceId: string, pluginId: string): Promise<boolean> {
      const result = await transport.request<SiteDataClearResult>("data.clear_site_data", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return result.cleared;
    },
  };
}
