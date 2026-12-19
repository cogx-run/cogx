// 插件引导数据解析与实例/元数据快照映射：纯逻辑，不依赖页面 DOM。

export interface InstanceBootstrap {
  workspace_id: string;
  plugin_id: string;
  source: string;
  plugin_name: string;
  mode: string;
}

/// 引导数据里的 solo 外观默认值。
export interface SoloBootstrap {
  width: number;
  height: number;
  min_width: number;
  min_height: number;
  frame: boolean;
  transparent: boolean;
}

/// 引导数据里的原始 meta 对象。
export interface MetaBootstrap {
  title: string;
  description: string;
  version: string;
  keywords: string[];
  icon: string | null;
  default_mode: string;
  navbar: boolean;
  solo: SoloBootstrap;
  permissions: {
    network: Array<{ host: string; reason: string | null }>;
    workspace: Array<{ access: string; reason: string | null }>;
  };
  config: Record<string, unknown>;
}

/// 插件页引导数据：令牌、WS 地址、实例信息与原始 meta。
export interface PluginBootstrap {
  role: "plugin";
  token: string;
  ws_url: string;
  instance: InstanceBootstrap;
  meta: MetaBootstrap;
}

/// window.cogx.instance 的只读实例信息。
export interface CogxInstance {
  workspaceId: string;
  pluginId: string;
  source: string;
  pluginName: string;
  mode: string;
}

/// window.cogx.meta 的合并降级元数据。
export interface CogxMeta {
  title: string;
  description: string;
  version: string;
  keywords: readonly string[];
  icon: string | null;
  defaultMode: string;
  navbar: boolean;
  solo: {
    width: number;
    height: number;
    minWidth: number;
    minHeight: number;
    frame: boolean;
    transparent: boolean;
  };
  permissions: {
    network: ReadonlyArray<{ host: string; reason: string | null }>;
    workspace: ReadonlyArray<{ access: string; reason: string | null }>;
  };
  config: Record<string, unknown>;
}

// 判断值是否为普通对象，用于解析不受信任的引导数据。
export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(record: Record<string, unknown>, key: string, fallback: string): string {
  const value = record[key];
  return typeof value === "string" && value.trim() !== "" ? value : fallback;
}

function readStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: string[] = [];
  for (const item of value) {
    if (typeof item === "string" && item.trim() !== "") {
      result.push(item);
    }
  }
  return result;
}

function parseSolo(raw: unknown): SoloBootstrap {
  const defaults: SoloBootstrap = {
    width: 360,
    height: 480,
    min_width: 200,
    min_height: 200,
    frame: false,
    transparent: false,
  };
  if (!isRecord(raw)) {
    return defaults;
  }
  const readPositive = (key: string, fallback: number): number => {
    const value = raw[key];
    return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : fallback;
  };
  return {
    width: readPositive("width", defaults.width),
    height: readPositive("height", defaults.height),
    min_width: readPositive("min_width", defaults.min_width),
    min_height: readPositive("min_height", defaults.min_height),
    frame: typeof raw["frame"] === "boolean" ? raw["frame"] : defaults.frame,
    transparent:
      typeof raw["transparent"] === "boolean" ? raw["transparent"] : defaults.transparent,
  };
}

function parsePermissions(raw: unknown): MetaBootstrap["permissions"] {
  const result: MetaBootstrap["permissions"] = { network: [], workspace: [] };
  if (!isRecord(raw)) {
    return result;
  }
  if (Array.isArray(raw["network"])) {
    for (const item of raw["network"]) {
      if (!isRecord(item) || typeof item["host"] !== "string") {
        continue;
      }
      result.network.push({
        host: item["host"],
        reason: typeof item["reason"] === "string" ? item["reason"] : null,
      });
    }
  }
  if (Array.isArray(raw["workspace"])) {
    for (const item of raw["workspace"]) {
      if (!isRecord(item) || typeof item["access"] !== "string") {
        continue;
      }
      result.workspace.push({
        access: item["access"],
        reason: typeof item["reason"] === "string" ? item["reason"] : null,
      });
    }
  }
  return result;
}

function parseMeta(raw: unknown, pluginName: string): MetaBootstrap {
  const record = isRecord(raw) ? raw : {};
  return {
    title: readString(record, "title", pluginName),
    description: readString(record, "description", ""),
    version: readString(record, "version", "0.0.0"),
    keywords: readStringArray(record["keywords"]),
    icon: typeof record["icon"] === "string" ? record["icon"] : null,
    default_mode: readString(record, "default_mode", "dock"),
    navbar: typeof record["navbar"] === "boolean" ? record["navbar"] : false,
    solo: parseSolo(record["solo"]),
    permissions: parsePermissions(record["permissions"]),
    config: isRecord(record["config"]) ? record["config"] : {},
  };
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
    meta: parseMeta(parsed["meta"], pluginName),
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

// 映射为 window.cogx.meta 的只读快照，同样使用 camelCase。
export function toCogxMeta(bootstrap: PluginBootstrap): CogxMeta {
  const meta = bootstrap.meta;
  return {
    title: meta.title,
    description: meta.description,
    version: meta.version,
    keywords: Object.freeze([...meta.keywords]),
    icon: meta.icon,
    defaultMode: meta.default_mode,
    navbar: meta.navbar,
    solo: Object.freeze({
      width: meta.solo.width,
      height: meta.solo.height,
      minWidth: meta.solo.min_width,
      minHeight: meta.solo.min_height,
      frame: meta.solo.frame,
      transparent: meta.solo.transparent,
    }),
    permissions: Object.freeze({
      network: Object.freeze(meta.permissions.network.map((item) => ({ ...item }))),
      workspace: Object.freeze(meta.permissions.workspace.map((item) => ({ ...item }))),
    }),
    config: { ...meta.config },
  };
}
