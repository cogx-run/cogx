// 源码导入：准备暂存区、批量导入与剪贴板导入。

import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostTransport } from "@host-api/transport";
import type {
  ImportClipboardResult,
  ImportStagingResult,
  PrepareStagingResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createImportHostApi(transport: HostTransport) {
  async function pluginImportPrepare(stagingId: string): Promise<PrepareStagingResult> {
    return transport.request<PrepareStagingResult>("plugin.import.prepare", {
      staging_id: stagingId,
    });
  }

  async function pluginImportCommit(
    workspaceId: string,
    stagingIds: string[],
  ): Promise<ImportOutcomeView[]> {
    const result = await transport.request<ImportStagingResult>("plugin.import.commit", {
      workspace_id: workspaceId,
      staging_ids: stagingIds,
    });
    return result.outcomes;
  }

  async function pluginImportClipboard(
    workspaceId: string,
    html: string,
    name?: string,
  ): Promise<ImportOutcomeView> {
    const params: { [key: string]: JsonValue } = {
      workspace_id: workspaceId,
      html,
    };
    if (name !== undefined && name.length > 0) {
      params["name"] = name;
    }
    const result = await transport.request<ImportClipboardResult>(
      "plugin.import.clipboard",
      params,
    );
    return result.outcome;
  }

  return {
    pluginImportPrepare,
    pluginImportCommit,
    pluginImportClipboard,
  };
}
