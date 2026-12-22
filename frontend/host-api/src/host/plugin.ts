// 插件管理：清单、合并更新、配置、克隆、运行窗口、外观与删除。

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
  PluginUpdatePatch,
  RunningPluginListResult,
  RunningPluginResult,
  SiteDataClearResult,
  WindowAppearancePatch,
} from "@host-api/host-types";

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
  return body;
}

// 创建该域宿主 API 客户端。
export function createPluginHostApi(transport: HostTransport) {
  async function pluginList(workspaceId: string): Promise<PluginView[]> {
    const result = await transport.request<PluginListResult>("plugin.list", {
      workspace_id: workspaceId,
    });
    return result.plugins;
  }

  async function pluginUpdate(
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
  }

  async function pluginConfigGet(workspaceId: string, pluginId: string): Promise<PluginConfigInfo> {
    const result = await transport.request<PluginConfigResult>("plugin.config.get", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return { config: result.config, schema: result.schema };
  }

  async function pluginConfigSet(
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
  }

  async function pluginReadme(workspaceId: string, pluginId: string): Promise<PluginReadme | null> {
    const result = await transport.request<PluginReadmeResult>("plugin.readme", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.readme;
  }

  async function pluginOpen(workspaceId: string, pluginId: string): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.open", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function pluginClose(workspaceId: string, pluginId: string): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.close", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function pluginDelete(workspaceId: string, pluginId: string): Promise<boolean> {
    const result = await transport.request<PluginDeleteResult>("plugin.delete", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.removed;
  }

  async function pluginClone(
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

  async function pluginOpenSourceDir(workspaceId: string, pluginId: string): Promise<void> {
    await transport.request("plugin.open_source_dir", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
  }

  async function pluginClearSiteData(workspaceId: string, pluginId: string): Promise<boolean> {
    const result = await transport.request<SiteDataClearResult>("plugin.clear_site_data", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.cleared;
  }

  async function pluginRunningList(workspaceId: string): Promise<RunningPluginView[]> {
    const result = await transport.request<RunningPluginListResult>("plugin.running_list", {
      workspace_id: workspaceId,
    });
    return result.plugins;
  }

  async function pluginWindowUpdate(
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
    const result = await transport.request<RunningPluginResult>("plugin.window.update", params);
    return result.plugin;
  }

  async function pluginWindowSwitchMode(
    workspaceId: string,
    pluginId: string,
    mode: PluginMode,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("plugin.window.switch_mode", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      mode,
    });
    return result.plugin;
  }

  async function pluginWindowCenter(
    workspaceId: string,
    pluginId: string,
  ): Promise<RunningPluginView> {
    const result = await transport.request<RunningPluginResult>("plugin.window.center", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function pluginWindowDevtools(
    workspaceId: string,
    pluginId: string,
    open: boolean,
  ): Promise<RunningPluginView> {
    const result = await transport.request<RunningPluginResult>("plugin.window.devtools", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      open,
    });
    return result.plugin;
  }

  return {
    pluginList,
    pluginUpdate,
    pluginConfigGet,
    pluginConfigSet,
    pluginReadme,
    pluginOpen,
    pluginClose,
    pluginDelete,
    pluginClone,
    pluginOpenSourceDir,
    pluginClearSiteData,
    pluginRunningList,
    pluginWindowUpdate,
    pluginWindowSwitchMode,
    pluginWindowCenter,
    pluginWindowDevtools,
  };
}
