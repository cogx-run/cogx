// 插件域宿主 API：清单、更新、配置、源码操作、导入与运行实例窗口。

import type { ImportOutcomeView } from "@cogx/shared/types/ImportOutcomeView";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { PluginUpdatePatch } from "@cogx/shared/types/PluginUpdatePatch";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/host-api/transport";
import type { PluginApi, WindowAppearancePatch } from "@cogx/host-api/host-types";
import type {
  ImportClipboardResult,
  ImportStagingResult,
  PluginConfigInfo,
  PluginConfigResult,
  PluginConfigSaveResult,
  PluginDeleteResult,
  PluginListResult,
  PluginReadmeResult,
  PluginResult,
  PrepareStagingResult,
  RunningPluginListResult,
  RunningPluginResult,
} from "@cogx/host-api/host-wire";

// 把可选的插件补丁转成 wire 形状，忽略未提供的字段。
function buildPluginPatch(patch: PluginUpdatePatch): { [key: string]: JsonValue } {
  const body: { [key: string]: JsonValue } = {};
  if (patch.favorited !== undefined) {
    body["favorited"] = patch.favorited;
  }
  if (patch.enabled !== undefined) {
    body["enabled"] = patch.enabled;
  }
  if (patch.auto_reload !== undefined) {
    body["auto_reload"] = patch.auto_reload;
  }
  if (patch.navbar !== undefined) {
    body["navbar"] = patch.navbar;
  }
  if (patch.open_with_workspace !== undefined) {
    body["open_with_workspace"] = patch.open_with_workspace;
  }
  if (patch.default_mode === null) {
    body["clear_default_mode"] = true;
  } else if (patch.default_mode !== undefined) {
    body["default_mode"] = patch.default_mode;
  }
  if (patch.clear_default_mode === true) {
    body["clear_default_mode"] = true;
  }
  return body;
}

// 创建插件域客户端：plugin 下含 config / import / runtime 子命名空间。
export function createPluginApi(transport: HostTransport): PluginApi {
  return {
    async list(workspaceId: string): Promise<PluginView[]> {
      const result = await transport.request<PluginListResult>("plugin.list", {
        workspace_id: workspaceId,
      });
      return result.plugins;
    },

    async update(
      workspaceId: string,
      pluginId: string,
      patch: PluginUpdatePatch,
    ): Promise<PluginView> {
      const result = await transport.request<PluginResult>("plugin.update", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
        patch: buildPluginPatch(patch),
      });
      return result.plugin;
    },

    config: {
      async get(workspaceId: string, pluginId: string): Promise<PluginConfigInfo> {
        const result = await transport.request<PluginConfigResult>("plugin.config.get", {
          workspace_id: workspaceId,
          plugin_id: pluginId,
        });
        return { config: result.config, schema: result.schema };
      },

      async set(
        workspaceId: string,
        pluginId: string,
        config: PluginConfig,
      ): Promise<PluginConfig> {
        const result = await transport.request<PluginConfigSaveResult>("plugin.config.set", {
          workspace_id: workspaceId,
          plugin_id: pluginId,
          config,
        });
        return result.config;
      },
    },

    async readme(workspaceId: string, pluginId: string): Promise<PluginReadme | null> {
      const result = await transport.request<PluginReadmeResult>("plugin.readme", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return result.readme;
    },

    async open(workspaceId: string, pluginId: string): Promise<PluginView> {
      const result = await transport.request<PluginResult>("plugin.open", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return result.plugin;
    },

    async close(workspaceId: string, pluginId: string): Promise<PluginView> {
      const result = await transport.request<PluginResult>("plugin.close", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return result.plugin;
    },

    async delete(workspaceId: string, pluginId: string): Promise<boolean> {
      const result = await transport.request<PluginDeleteResult>("plugin.delete", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      return result.removed;
    },

    async clone(workspaceId: string, pluginId: string, copyData = false): Promise<PluginView> {
      const result = await transport.request<PluginResult>("plugin.clone", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
        copy_data: copyData,
      });
      return result.plugin;
    },

    async openSourceDir(workspaceId: string, pluginId: string): Promise<void> {
      await transport.request("plugin.open_source_dir", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
    },

    import: {
      async prepare(stagingId: string): Promise<PrepareStagingResult> {
        return transport.request<PrepareStagingResult>("plugin.import.prepare", {
          staging_id: stagingId,
        });
      },

      async commit(workspaceId: string, stagingIds: string[]): Promise<ImportOutcomeView[]> {
        const result = await transport.request<ImportStagingResult>("plugin.import.commit", {
          workspace_id: workspaceId,
          staging_ids: stagingIds,
        });
        return result.outcomes;
      },

      async clipboard(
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
      },
    },

    runtime: {
      async list(workspaceId: string): Promise<RunningPluginView[]> {
        const result = await transport.request<RunningPluginListResult>("plugin.runtime.list", {
          workspace_id: workspaceId,
        });
        return result.plugins;
      },

      window: {
        async update(
          workspaceId: string,
          pluginId: string,
          patch: WindowAppearancePatch,
        ): Promise<RunningPluginView> {
          const params: { [key: string]: JsonValue } = {
            workspace_id: workspaceId,
            plugin_id: pluginId,
          };
          if (patch.always_on_top !== undefined) {
            params["always_on_top"] = patch.always_on_top;
          }
          if (patch.click_through !== undefined) {
            params["click_through"] = patch.click_through;
          }
          if (patch.frame !== undefined) {
            params["frame"] = patch.frame;
          }
          if (patch.opacity !== undefined) {
            params["opacity"] = patch.opacity;
          }
          if (patch.background_color !== undefined) {
            params["background_color"] = patch.background_color;
          }
          const result = await transport.request<RunningPluginResult>(
            "plugin.runtime.window.update",
            params,
          );
          return result.plugin;
        },

        async switchMode(
          workspaceId: string,
          pluginId: string,
          mode: PluginMode,
        ): Promise<PluginView> {
          const result = await transport.request<PluginResult>(
            "plugin.runtime.window.switch_mode",
            {
              workspace_id: workspaceId,
              plugin_id: pluginId,
              mode,
            },
          );
          return result.plugin;
        },

        async center(workspaceId: string, pluginId: string): Promise<RunningPluginView> {
          const result = await transport.request<RunningPluginResult>(
            "plugin.runtime.window.center",
            {
              workspace_id: workspaceId,
              plugin_id: pluginId,
            },
          );
          return result.plugin;
        },

        async devtools(
          workspaceId: string,
          pluginId: string,
          open: boolean,
        ): Promise<RunningPluginView> {
          const result = await transport.request<RunningPluginResult>(
            "plugin.runtime.window.devtools",
            {
              workspace_id: workspaceId,
              plugin_id: pluginId,
              open,
            },
          );
          return result.plugin;
        },
      },
    },
  };
}
