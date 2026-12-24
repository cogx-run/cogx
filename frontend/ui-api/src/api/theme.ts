// 主题域 API：列表、选择、说明书、克隆与删除；筛选与置灰由前端组合。

import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { ThemeApi } from "@cogx/ui-api/host-types";

// 创建主题域客户端：方法名与 wire 的 theme.* 一一对应。
export function createThemeApi(transport: HostTransport): ThemeApi {
  return {
    async list(workspaceId?: string): Promise<ThemeView[]> {
      const params: { [key: string]: JsonValue } = {};
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      const result = await transport.request<{ themes: ThemeView[] }>("theme.list", params);
      return result.themes;
    },

    async set(theme: string, workspaceId?: string): Promise<void> {
      const params: { [key: string]: JsonValue } = { theme };
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      await transport.request("theme.set", params);
    },

    async readme(themeId: string, workspaceId?: string): Promise<PluginReadme | null> {
      const params: { [key: string]: JsonValue } = { theme_id: themeId };
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      const result = await transport.request<{ readme: PluginReadme | null }>(
        "theme.readme",
        params,
      );
      return result.readme;
    },

    async clone(workspaceId: string, themeId: string): Promise<ThemeView> {
      const result = await transport.request<{ theme: ThemeView }>("theme.clone", {
        workspace_id: workspaceId,
        theme_id: themeId,
      });
      return result.theme;
    },

    async delete(themeId: string, workspaceId?: string): Promise<void> {
      const params: { [key: string]: JsonValue } = { theme_id: themeId };
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      await transport.request("theme.delete", params);
    },
  };
}
