// 日志域宿主 API：分页查询、导出与清理。

import type { LogCleanupResult } from "@cogx/shared/types/LogCleanupResult";
import type { LogExportResult } from "@cogx/shared/types/LogExportResult";
import type { LogQueryResult } from "@cogx/shared/types/LogQueryResult";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type {
  LogApi,
  LogCleanupQuery,
  LogFilterParams,
  LogListQuery,
} from "@cogx/ui-api/host-types";

// 把日志筛选条件转成 snake_case JSON 参数，忽略未提供的字段。
function buildLogFilterJson(params: LogFilterParams): { [key: string]: JsonValue } {
  const result: { [key: string]: JsonValue } = {};
  if (params.log_type !== undefined && params.log_type.length > 0) {
    result["log_type"] = params.log_type;
  }
  if (params.levels !== undefined && params.levels.length > 0) {
    result["levels"] = params.levels;
  }
  if (params.workspace_id !== undefined && params.workspace_id.length > 0) {
    result["workspace_id"] = params.workspace_id;
  }
  if (params.plugin_id !== undefined && params.plugin_id.length > 0) {
    result["plugin_id"] = params.plugin_id;
  }
  return result;
}

// 创建日志域客户端：方法名与 wire 的 log.* 一一对应。
export function createLogApi(transport: HostTransport): LogApi {
  return {
    async list(params: LogListQuery): Promise<LogQueryResult> {
      const request: { [key: string]: JsonValue } = buildLogFilterJson(params);
      if (params.page !== undefined) {
        request["page"] = params.page;
      }
      if (params.page_size !== undefined) {
        request["page_size"] = params.page_size;
      }
      return transport.request<LogQueryResult>("log.list", request);
    },

    async export(params: LogFilterParams): Promise<LogExportResult> {
      return transport.request<LogExportResult>("log.export", buildLogFilterJson(params));
    },

    async cleanup(params: LogCleanupQuery): Promise<LogCleanupResult> {
      const request: { [key: string]: JsonValue } = {};
      if (params.log_type !== undefined && params.log_type.length > 0) {
        request["log_type"] = params.log_type;
      }
      if (params.before_date !== undefined && params.before_date.length > 0) {
        request["before_date"] = params.before_date;
      }
      if (params.from_date !== undefined && params.from_date.length > 0) {
        request["from_date"] = params.from_date;
      }
      if (params.to_date !== undefined && params.to_date.length > 0) {
        request["to_date"] = params.to_date;
      }
      return transport.request<LogCleanupResult>("log.cleanup", request);
    },
  };
}
