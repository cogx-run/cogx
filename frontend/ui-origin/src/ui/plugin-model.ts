// 插件视图模型：前端把插件资源、登记记录、运行实例、授权与占用组合成展示用结构。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { InstanceState } from "@cogx/shared/types/InstanceState";
import type { PluginEntry } from "@cogx/shared/types/PluginEntry";
import type { PluginMeta } from "@cogx/shared/types/PluginMeta";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetId } from "@cogx/shared/types/PresetId";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { HostApi } from "@cogx/ui-api/host-types";

/// 前端组合后的插件展示模型。
export interface PluginViewModel {
  plugin_id: string;
  source: string;
  plugin_name: string;
  installed: boolean;
  domain: string;
  icon_path: string | null;
  meta: PluginMeta | null;
  record: PluginEntry | null;
  title: string;
  description: string;
  version: string;
  author: string;
  keywords: string[];
  icon: string | null;
  is_weblet: boolean;
  configurable: boolean;
  default_mode: PluginMode;
  favorited: boolean;
  enabled: boolean;
  auto_reload: boolean;
  navbar: boolean;
  open_with_workspace: boolean;
  authorized_network: boolean;
  authorized_workspace: boolean;
  running: boolean;
  running_mode: PluginMode | null;
  running_preset_id: PresetId | null;
  state: InstanceState | null;
  code_bytes: number;
  data_bytes: number;
}

/// 组合插件模型时可选关联的原始资源。
export interface PluginModelExtras {
  runtime?: RunningPluginView | null;
  permission?: AuthRecord | null;
  usage?: PluginUsageView | null;
}

/// 拼出插件图标地址：插件域 + 当前服务端口 + 规范化图标路径；无图标返回 null。
export function pluginIconUrl(
  plugin: Pick<PluginViewModel, "domain" | "icon_path">,
): string | null {
  if (plugin.icon_path === null || plugin.icon_path.length === 0) {
    return null;
  }
  return `http://${plugin.domain}:${window.location.port}/${plugin.icon_path}`;
}

/// 按前端规则组合插件展示模型：有效开关、兼容性与派生字段都在这里计算。
export function buildPluginModel(
  plugin: PluginView,
  extras: PluginModelExtras = {},
): PluginViewModel {
  const meta = plugin.meta;
  const record = plugin.record;
  const isWeblet = meta !== null && meta.weblet !== null;
  const config = meta?.config;
  const configurable =
    typeof config === "object" &&
    config !== null &&
    !Array.isArray(config) &&
    Object.keys(config).length > 0;
  const favorited = record?.favorited ?? false;
  const enabled =
    plugin.source === "built-in"
      ? (record?.enabled ?? true)
      : favorited && (record?.enabled ?? false);
  const autoReload = record?.auto_reload ?? false;
  const openWithWorkspace = record?.open_with_workspace ?? false;
  const navbar = record?.navbar ?? (isWeblet ? true : (meta?.navbar ?? false));
  const defaultMode: PluginMode = isWeblet
    ? "solo"
    : (record?.default_mode ?? meta?.default_mode ?? "dock");
  const permission = extras.permission ?? null;
  const runtime = extras.runtime ?? null;
  const usage = extras.usage ?? null;
  return {
    plugin_id: plugin.plugin_id,
    source: plugin.source,
    plugin_name: plugin.plugin_name,
    installed: plugin.installed,
    domain: plugin.domain,
    icon_path: plugin.icon_path,
    meta,
    record,
    title: meta?.title ?? plugin.plugin_name,
    description: meta?.description ?? "",
    version: meta?.version ?? "0.0.0",
    author: meta?.author ?? "",
    keywords: meta?.keywords ?? [],
    icon: meta?.icon ?? null,
    is_weblet: isWeblet,
    configurable,
    default_mode: defaultMode,
    favorited,
    enabled,
    auto_reload: autoReload,
    navbar,
    open_with_workspace: openWithWorkspace,
    authorized_network: permission !== null && permission.network.length > 0,
    authorized_workspace:
      permission !== null &&
      (permission.workspace.read.length > 0 || permission.workspace.write.length > 0),
    running: runtime !== null,
    running_mode: runtime?.mode ?? null,
    running_preset_id: runtime?.preset_id ?? null,
    state: runtime?.state ?? null,
    code_bytes: usage?.code_bytes ?? 0,
    data_bytes: usage?.data_bytes ?? 0,
  };
}

/// 批量加载插件模型时可选的关联资源开关。
export interface LoadPluginOptions {
  includeRuntime?: boolean;
  includePermissions?: boolean;
  includeUsage?: boolean;
}

/// 拉取插件资源并按需关联运行实例、授权与占用数据。
export async function loadPluginModels(
  api: HostApi,
  workspaceId: string,
  options: LoadPluginOptions = {},
): Promise<PluginViewModel[]> {
  const includeRuntime = options.includeRuntime ?? true;
  const includePermissions = options.includePermissions ?? false;
  const includeUsage = options.includeUsage ?? false;
  const [plugins, permissions, instances, report] = await Promise.all([
    api.plugin.list(workspaceId),
    includePermissions ? api.permission.list(workspaceId) : Promise.resolve([]),
    includeRuntime ? api.plugin.runtime.list(workspaceId) : Promise.resolve([]),
    includeUsage ? api.data.report(workspaceId) : Promise.resolve(null),
  ]);
  const permissionMap = new Map<string, AuthRecord>();
  for (const item of permissions) {
    permissionMap.set(item.plugin_id, item.record);
  }
  const instanceMap = new Map<string, RunningPluginView>();
  for (const item of instances) {
    instanceMap.set(item.plugin_id, item);
  }
  const usageMap = new Map<string, PluginUsageView>();
  if (report !== null) {
    for (const item of report.plugins) {
      usageMap.set(item.plugin_id, item);
    }
  }
  const models: PluginViewModel[] = [];
  for (const plugin of plugins) {
    models.push(
      buildPluginModel(plugin, {
        permission: permissionMap.get(plugin.plugin_id) ?? null,
        runtime: instanceMap.get(plugin.plugin_id) ?? null,
        usage: usageMap.get(plugin.plugin_id) ?? null,
      }),
    );
  }
  return models;
}
