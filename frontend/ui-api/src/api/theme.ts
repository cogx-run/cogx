// 主题域 API：列表、详情、选择、克隆、删除与时间表；筛选与兼容判断由前端组合。

import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { ThemeApi } from "@cogx/ui-api/host-types";
import type { ThemeDetailResult, ThemeScheduleResult } from "@cogx/ui-api/host-wire";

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

    async detail(
      themeId: string,
      workspaceId?: string,
    ): Promise<{ theme: ThemeView; readme: PluginReadme | null }> {
      const params: { [key: string]: JsonValue } = { theme_id: themeId };
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      const result = await transport.request<ThemeDetailResult>("theme.detail", params);
      return { theme: result.theme, readme: result.readme };
    },

    async set(theme: string, workspaceId?: string): Promise<void> {
      const params: { [key: string]: JsonValue } = { theme };
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      await transport.request("theme.set", params);
    },

    schedule: {
      async get(workspaceId?: string): Promise<ThemeScheduleConfig> {
        const params: { [key: string]: JsonValue } = {};
        if (workspaceId !== undefined) {
          params["workspace_id"] = workspaceId;
        }
        const result = await transport.request<ThemeScheduleResult>("theme.schedule.get", params);
        return result.schedule;
      },

      async set(schedule: ThemeScheduleConfig, workspaceId?: string): Promise<ThemeScheduleConfig> {
        const params: { [key: string]: JsonValue } = { schedule };
        if (workspaceId !== undefined) {
          params["workspace_id"] = workspaceId;
        }
        const result = await transport.request<ThemeScheduleResult>("theme.schedule.set", params);
        return result.schedule;
      },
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
