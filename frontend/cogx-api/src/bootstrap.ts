// 插件引导数据解析与实例快照映射：纯逻辑，不依赖页面 DOM。

export interface InstanceBootstrap {
  workspace_id: string;
  plugin_id: string;
  source: string;
  plugin_name: string;
  mode: string;
}

export interface PluginBootstrap {
  role: "plugin";
  token: string;
  ws_url: string;
  instance: InstanceBootstrap;
}

export interface CogxInstance {
  workspaceId: string;
  pluginId: string;
  source: string;
  pluginName: string;
  mode: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 解析并校验服务端注入的引导数据；角色不符或字段缺失一律返回 null。
export function parsePluginBootstrap(raw: string): PluginBootstrap | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!isRecord(parsed)) {
    return null;
  }
  if (parsed["role"] !== "plugin") {
    return null;
  }
  const token = parsed["token"];
  const wsUrl = parsed["ws_url"];
  const instance = parsed["instance"];
  if (typeof token !== "string" || typeof wsUrl !== "string") {
    return null;
  }
  if (!isRecord(instance)) {
    return null;
  }
  const workspaceId = instance["workspace_id"];
  const pluginId = instance["plugin_id"];
  const source = instance["source"];
  const pluginName = instance["plugin_name"];
  const mode = instance["mode"];
  if (
    typeof workspaceId !== "string" ||
    typeof pluginId !== "string" ||
    typeof source !== "string" ||
    typeof pluginName !== "string" ||
    typeof mode !== "string"
  ) {
    return null;
  }
  return {
    role: "plugin",
    token,
    ws_url: wsUrl,
    instance: {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      source,
      plugin_name: pluginName,
      mode,
    },
  };
}

// 映射为 window.cogx.instance 的公开快照；对外 API 使用 3.1 文档的 camelCase 字段名。
export function toCogxInstance(bootstrap: PluginBootstrap): CogxInstance {
  return {
    workspaceId: bootstrap.instance.workspace_id,
    pluginId: bootstrap.instance.plugin_id,
    source: bootstrap.instance.source,
    pluginName: bootstrap.instance.plugin_name,
    mode: bootstrap.instance.mode,
  };
}
