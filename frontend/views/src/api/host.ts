// 宿主 API 客户端：强类型封装工作区与插件方法，wire 字段保持 snake_case。

import type { PluginView } from "@shared/types/PluginView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostTransport } from "@src/api/transport";

export interface HostApi {
  listWorkspaces(): Promise<WorkspaceView[]>;
  registerWorkspace(path: string, name?: string, openOnStartup?: boolean): Promise<WorkspaceView>;
  openWorkspace(workspaceId: string): Promise<WorkspaceView>;
  closeWorkspace(workspaceId: string): Promise<WorkspaceView>;
  listPlugins(workspaceId: string): Promise<PluginView[]>;
  setPluginFavorite(workspaceId: string, pluginId: string, favorited: boolean): Promise<PluginView>;
  setPluginEnabled(workspaceId: string, pluginId: string, enabled: boolean): Promise<PluginView>;
  openPlugin(workspaceId: string, pluginId: string): Promise<PluginView>;
  closePlugin(workspaceId: string, pluginId: string): Promise<PluginView>;
  onPush(handler: (event: string, data: JsonValue) => void): void;
}

interface WorkspaceListResult {
  workspaces: WorkspaceView[];
}

interface WorkspaceResult {
  workspace: WorkspaceView;
}

interface PluginListResult {
  plugins: PluginView[];
}

interface PluginResult {
  plugin: PluginView;
}

// 创建宿主 API 客户端；每个方法只做参数整形与结果解包。
export function createHostApi(transport: HostTransport): HostApi {
  async function listWorkspaces(): Promise<WorkspaceView[]> {
    const result = await transport.request<WorkspaceListResult>("workspace.list", {});
    return result.workspaces;
  }

  async function registerWorkspace(
    path: string,
    name?: string,
    openOnStartup = false,
  ): Promise<WorkspaceView> {
    const params: { [key: string]: JsonValue } = {
      path,
      open_on_startup: openOnStartup,
    };
    if (name !== undefined) {
      params["name"] = name;
    }
    const result = await transport.request<WorkspaceResult>("workspace.register", params);
    return result.workspace;
  }

  async function openWorkspace(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.open", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

  async function closeWorkspace(workspaceId: string): Promise<WorkspaceView> {
    const result = await transport.request<WorkspaceResult>("workspace.close", {
      workspace_id: workspaceId,
    });
    return result.workspace;
  }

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

  function onPush(handler: (event: string, data: JsonValue) => void): void {
    transport.setPushHandler((frame) => {
      handler(frame.event, frame.data);
    });
  }

  return {
    listWorkspaces,
    registerWorkspace,
    openWorkspace,
    closeWorkspace,
    listPlugins,
    setPluginFavorite,
    setPluginEnabled,
    openPlugin,
    closePlugin,
    onPush,
  };
}
