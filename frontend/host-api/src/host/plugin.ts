// 插件管理：清单、收藏、启停、配置、克隆、运行窗口、外观与删除。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginReadme } from "@shared/types/PluginReadme";
import type { PluginView } from "@shared/types/PluginView";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { HostTransport } from "@host-api/transport";
import type {
  PluginConfigInfo,
  PluginConfigResult,
  PluginConfigSaveResult,
  PluginDeleteResult,
  PluginListResult,
  PluginReadmeResult,
  PluginResult,
  RunningPluginListResult,
  RunningPluginResult,
  SiteDataClearResult,
  WindowAppearancePatch,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createPluginHostApi(transport: HostTransport) {
  async function listPlugins(workspaceId: string): Promise<PluginView[]> {
    const result = await transport.request<PluginListResult>("plugin.list", {
      workspace_id: workspaceId,
    });
    return result.plugins;
  }

  async function setPluginFavorite(
    workspaceId: string,
    pluginId: string,
    favorited: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_favorite", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      favorited,
    });
    return result.plugin;
  }

  async function setPluginEnabled(
    workspaceId: string,
    pluginId: string,
    enabled: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_enabled", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      enabled,
    });
    return result.plugin;
  }

  async function setPluginAutoReload(
    workspaceId: string,
    pluginId: string,
    autoReload: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_auto_reload", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      auto_reload: autoReload,
    });
    return result.plugin;
  }

  async function setPluginNavbar(
    workspaceId: string,
    pluginId: string,
    navbar: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_navbar", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      navbar,
    });
    return result.plugin;
  }

  async function setPluginOpenWithWorkspace(
    workspaceId: string,
    pluginId: string,
    openWithWorkspace: boolean,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_open_with_workspace", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      open_with_workspace: openWithWorkspace,
    });
    return result.plugin;
  }

  async function setPluginDefaultMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode | null,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.set_default_mode", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      mode,
    });
    return result.plugin;
  }

  async function getPluginConfig(workspaceId: string, pluginId: string): Promise<PluginConfigInfo> {
    const result = await transport.request<PluginConfigResult>("plugin.get_config", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return { config: result.config, schema: result.schema };
  }

  async function setPluginConfig(
    workspaceId: string,
    pluginId: string,
    config: PluginConfig,
  ): Promise<PluginConfig> {
    const result = await transport.request<PluginConfigSaveResult>("plugin.set_config", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      config,
    });
    return result.config;
  }

  async function getPluginReadme(
    workspaceId: string,
    pluginId: string,
  ): Promise<PluginReadme | null> {
    const result = await transport.request<PluginReadmeResult>("plugin.get_readme", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.readme;
  }

  async function deletePlugin(workspaceId: string, pluginId: string): Promise<boolean> {
    const result = await transport.request<PluginDeleteResult>("plugin.delete", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.removed;
  }

  async function openPluginSourceDir(workspaceId: string, pluginId: string): Promise<void> {
    await transport.request("plugin.open_source_dir", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
  }

  async function clearPluginSiteData(workspaceId: string, pluginId: string): Promise<boolean> {
    const result = await transport.request<SiteDataClearResult>("plugin.clear_site_data", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.cleared;
  }

  async function openPlugin(workspaceId: string, pluginId: string): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.open", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function closePlugin(workspaceId: string, pluginId: string): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.close", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function clonePlugin(
    workspaceId: string,
    pluginId: string,
    copyData = false,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.clone", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      copy_data: copyData,
    });
    return result.plugin;
  }

  async function listRunningPlugins(workspaceId: string): Promise<RunningPluginView[]> {
    const result = await transport.request<RunningPluginListResult>("plugin.running_list", {
      workspace_id: workspaceId,
    });
    return result.plugins;
  }

  async function setWindowAppearance(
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
      "plugin.set_window_appearance",
      params,
    );
    return result.plugin;
  }

  async function switchPluginMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.switch_mode", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      mode,
    });
    return result.plugin;
  }

  async function centerPluginWindow(
    workspaceId: string,
    pluginId: string,
  ): Promise<RunningPluginView> {
    const result = await transport.request<RunningPluginResult>("plugin.center_window", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function setWindowDevtools(
    workspaceId: string,
    pluginId: string,
    open: boolean,
  ): Promise<RunningPluginView> {
    const result = await transport.request<RunningPluginResult>("plugin.set_window_devtools", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      open,
    });
    return result.plugin;
  }

  return {
    listPlugins,
    setPluginFavorite,
    setPluginEnabled,
    setPluginAutoReload,
    setPluginNavbar,
    setPluginOpenWithWorkspace,
    setPluginDefaultMode,
    getPluginConfig,
    setPluginConfig,
    getPluginReadme,
    deletePlugin,
    openPluginSourceDir,
    clearPluginSiteData,
    openPlugin,
    closePlugin,
    clonePlugin,
    listRunningPlugins,
    setWindowAppearance,
    switchPluginMode,
    centerPluginWindow,
    setWindowDevtools,
  };
}
