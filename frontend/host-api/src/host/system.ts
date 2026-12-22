// 宿主系统能力：代理、开机自启、日志、缓存、全局设置、语言与挂载源。

import type { CacheReportView } from "@shared/types/CacheReportView";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { LogCleanupResult } from "@shared/types/LogCleanupResult";
import type { LogExportResult } from "@shared/types/LogExportResult";
import type { LogQueryResult } from "@shared/types/LogQueryResult";
import type { MountSourceView } from "@shared/types/MountSourceView";
import type { UiLabels } from "@shared/types/UiLabels";
import type { UiLanguage } from "@shared/types/UiLanguage";
import type { HostTransport } from "@host-api/transport";
import type {
  AutostartResult,
  CacheCleanResult,
  CacheReportResult,
  LanguageResult,
  LogCleanupParams,
  LogFilterParams,
  LogQueryParams,
  MountSourceListResult,
  MountSourceRemoveResult,
  MountSourceResult,
  ProxyResult,
  SettingsPatch,
  SettingsResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createSystemHostApi(transport: HostTransport) {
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

  async function systemProxyGet(): Promise<string | null> {
    const result = await transport.request<ProxyResult>("system.proxy.get", {});
    return result.proxy;
  }

  async function systemProxySet(proxy: string | null): Promise<string | null> {
    const result = await transport.request<ProxyResult>("system.proxy.set", { proxy });
    return result.proxy;
  }

  async function systemAutostartGet(): Promise<boolean> {
    const result = await transport.request<AutostartResult>("system.autostart.get", {});
    return result.enabled;
  }

  async function systemAutostartSet(enabled: boolean): Promise<boolean> {
    const result = await transport.request<AutostartResult>("system.autostart.set", {
      enabled,
    });
    return result.enabled;
  }

  async function logQuery(params: LogQueryParams): Promise<LogQueryResult> {
    const request: { [key: string]: JsonValue } = buildLogFilterJson(params);
    if (params.offset !== undefined) {
      request["offset"] = params.offset;
    }
    if (params.limit !== undefined) {
      request["limit"] = params.limit;
    }
    return transport.request<LogQueryResult>("log.query", request);
  }

  async function logExport(params: LogFilterParams): Promise<LogExportResult> {
    return transport.request<LogExportResult>("log.export", buildLogFilterJson(params));
  }

  async function logCleanup(params: LogCleanupParams): Promise<LogCleanupResult> {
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
  }

  async function cacheList(): Promise<CacheReportView> {
    const result = await transport.request<CacheReportResult>("cache.list", {});
    return result.report;
  }

  async function cacheClean(stagingIds: string[], clearAll = false): Promise<CacheCleanResult> {
    return transport.request<CacheCleanResult>("cache.clean", {
      staging_ids: stagingIds,
      clear_all: clearAll,
    });
  }

  async function settingsGet(): Promise<GlobalSettings> {
    const result = await transport.request<SettingsResult>("settings.get", {});
    return result.settings;
  }

  async function settingsSet(patch: SettingsPatch): Promise<GlobalSettings> {
    const request: { [key: string]: JsonValue } = {};
    if (patch.startup_mode !== undefined) {
      request["startup_mode"] = patch.startup_mode;
    }
    if (patch.batch_startup_enabled !== undefined) {
      request["batch_startup_enabled"] = patch.batch_startup_enabled;
    }
    if (patch.exit_mode !== undefined) {
      request["exit_mode"] = patch.exit_mode;
    }
    const result = await transport.request<SettingsResult>("settings.set", request);
    return result.settings;
  }

  async function languageGet(): Promise<UiLanguage | null> {
    const result = await transport.request<LanguageResult>("language.get", {});
    return result.language;
  }

  async function languageSet(language: UiLanguage): Promise<UiLanguage> {
    const result = await transport.request<{ language: UiLanguage }>("language.set", {
      language,
    });
    return result.language;
  }

  async function uiSetLabels(labels: UiLabels): Promise<void> {
    const request: { [key: string]: JsonValue } = { ...labels };
    await transport.request("ui.set_labels", request);
  }

  async function sourceMountList(): Promise<MountSourceView[]> {
    const result = await transport.request<MountSourceListResult>("source.mount.list", {});
    return result.sources;
  }

  async function sourceMountRegister(path: string): Promise<MountSourceView> {
    const result = await transport.request<MountSourceResult>("source.mount.register", {
      path,
    });
    return result.source;
  }

  async function sourceMountRescan(sourceId: string): Promise<MountSourceView> {
    const result = await transport.request<MountSourceResult>("source.mount.rescan", {
      source_id: sourceId,
    });
    return result.source;
  }

  async function sourceMountRemove(sourceId: string): Promise<boolean> {
    const result = await transport.request<MountSourceRemoveResult>("source.mount.remove", {
      source_id: sourceId,
    });
    return result.removed;
  }

  return {
    systemProxyGet,
    systemProxySet,
    systemAutostartGet,
    systemAutostartSet,
    logQuery,
    logExport,
    logCleanup,
    cacheList,
    cacheClean,
    settingsGet,
    settingsSet,
    languageGet,
    languageSet,
    uiSetLabels,
    sourceMountList,
    sourceMountRegister,
    sourceMountRescan,
    sourceMountRemove,
  };
}
