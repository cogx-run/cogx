// 插件视图模型：前端把插件资源、登记记录、运行实例、授权与占用组合成展示用结构。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { InstanceState } from "@cogx/shared/types/InstanceState";
import type { PluginCategoryCounts } from "@cogx/shared/types/PluginCategoryCounts";
import type { PluginEntry } from "@cogx/shared/types/PluginEntry";
import type { PluginMeta } from "@cogx/shared/types/PluginMeta";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginListParams } from "@cogx/shared/types/PluginListParams";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetId } from "@cogx/shared/types/PresetId";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { HostApi } from "@cogx/ui-api";

/// 插件列表的启用状态筛选值：全部、仅启用或仅禁用。
export type EnabledFilter = "all" | "enabled" | "disabled";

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
  added: boolean;
  enabled: boolean;
  auto_reload: boolean;
  navbar: boolean;
  authorized_network: boolean;
  authorized_workspace: boolean;
  quota_mb: number;
  running: boolean;
  running_mode: PluginMode | null;
  running_preset_id: PresetId | null;
  /// 启动代次：每次启动或重启自增，用于判断承载 iframe 是否需要重载。
  launch_id: number;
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
  const isWeblet = meta !== null && meta.weblet !== null && meta.weblet !== undefined;
  const config = meta?.config;
  const configurable =
    typeof config === "object" &&
    config !== null &&
    !Array.isArray(config) &&
    Object.keys(config).length > 0;
  const added = record?.added ?? false;
  const enabled =
    plugin.source === "built-in" ? (record?.enabled ?? true) : added && (record?.enabled ?? false);
  const autoReload = record?.auto_reload ?? false;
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
    added,
    enabled,
    auto_reload: autoReload,
    navbar,
    authorized_network: permission !== null && permission.network.length > 0,
    authorized_workspace:
      permission !== null &&
      (permission.workspace.read.length > 0 || permission.workspace.write.length > 0),
    quota_mb: permission?.quota_mb ?? 1024,
    running: runtime !== null,
    running_mode: runtime?.mode ?? null,
    running_preset_id: runtime?.preset_id ?? null,
    launch_id: runtime?.launch_id ?? 0,
    state: runtime?.state ?? null,
    code_bytes: usage?.code_bytes ?? 0,
    data_bytes: usage?.data_bytes ?? 0,
  };
}

/// 批量加载插件模型时可选的关联资源开关与列表查询参数。
export interface LoadPluginOptions {
  includeRuntime?: boolean;
  includePermissions?: boolean;
  /// 转交给 `plugin.list` 的查询参数（搜索、筛选、排序）；分页由内部逐页拉全，调用方不传。
  listParams?: Omit<PluginListParams, "workspace_id" | "page" | "page_size">;
}

/// 插件模型与运行实例的批量拉取结果：供仓库一次拉取同时更新两个切片。
export interface PluginModelBundle {
  models: PluginViewModel[];
  instances: RunningPluginView[];
  sources: string[];
  category_counts: PluginCategoryCounts;
}

/// 一次拉取插件资源并组装展示模型，同时返回原始运行实例列表避免重复请求。
export async function loadPluginModelsBundle(
  api: HostApi,
  workspaceId: string,
  options: LoadPluginOptions = {},
): Promise<PluginModelBundle> {
  const includeRuntime = options.includeRuntime ?? true;
  const includePermissions = options.includePermissions ?? false;
  // 逐页拉全插件列表，同时取首尾的全局元数据（来源集合与分类计数）。
  const loadPlugins = async (): Promise<{
    items: PluginView[];
    sources: string[];
    category_counts: PluginCategoryCounts;
  }> => {
    const query = { page_size: 200, ...options.listParams, workspace_id: workspaceId };
    const first = await api.plugin.list({ ...query, page: 1 });
    const items = [...first.items];
    let page = 2;
    let hasMore = first.has_more;
    while (hasMore) {
      const next = await api.plugin.list({ ...query, page });
      items.push(...next.items);
      hasMore = next.has_more;
      page += 1;
    }
    return { items, sources: first.sources, category_counts: first.category_counts };
  };
  const [plugins, permissionItems, instanceItems] = await Promise.all([
    loadPlugins(),
    includePermissions
      ? collectAllPages((page) =>
          api.permission.list({ workspace_id: workspaceId, page, page_size: 200 }),
        )
      : Promise.resolve([]),
    includeRuntime
      ? collectAllPages((page) =>
          api.instance.list({ workspace_id: workspaceId, page, page_size: 200 }),
        )
      : Promise.resolve([]),
  ]);
  const permissionMap = new Map<string, AuthRecord>();
  for (const item of permissionItems) {
    permissionMap.set(item.plugin_id, item.record);
  }
  const instanceMap = new Map<string, RunningPluginView>();
  for (const item of instanceItems) {
    instanceMap.set(item.plugin_id, item);
  }
  const models: PluginViewModel[] = [];
  for (const plugin of plugins.items) {
    models.push(
      buildPluginModel(plugin, {
        permission: permissionMap.get(plugin.plugin_id) ?? null,
        runtime: instanceMap.get(plugin.plugin_id) ?? null,
      }),
    );
  }
  return {
    models,
    instances: instanceItems,
    sources: plugins.sources,
    category_counts: plugins.category_counts,
  };
}

/// 插件关联数据：运行实例与授权记录按插件标识索引。
export interface PluginRelationMaps {
  instances: Map<string, RunningPluginView>;
  permissions: Map<string, AuthRecord>;
}

// 逐页拉取全部列表项，避免单页 200 条上限造成截断。
async function collectAllPages<T>(
  fetchPage: (page: number) => Promise<{ items: T[]; has_more: boolean }>,
): Promise<T[]> {
  const items: T[] = [];
  let page = 1;
  for (;;) {
    const result = await fetchPage(page);
    for (const item of result.items) {
      items.push(item);
    }
    if (!result.has_more) {
      break;
    }
    page += 1;
  }
  return items;
}

/// 拉取工作区全部运行实例与授权记录，供页面按插件标识关联，避免分页/搜索时反复拉取全量。
export async function loadPluginRelationMaps(
  api: HostApi,
  workspaceId: string,
): Promise<PluginRelationMaps> {
  const [instances, permissions] = await Promise.all([
    collectAllPages((page) =>
      api.instance.list({ workspace_id: workspaceId, page, page_size: 200 }),
    ),
    collectAllPages((page) =>
      api.permission.list({ workspace_id: workspaceId, page, page_size: 200 }),
    ),
  ]);
  const instanceMap = new Map<string, RunningPluginView>();
  for (const item of instances) {
    instanceMap.set(item.plugin_id, item);
  }
  const permissionMap = new Map<string, AuthRecord>();
  for (const item of permissions) {
    permissionMap.set(item.plugin_id, item.record);
  }
  return { instances: instanceMap, permissions: permissionMap };
}

/// 拉取工作区插件占用统计索引，供页面按需合并到插件模型；与列表筛选分页解耦。
export async function loadPluginUsageMap(
  api: HostApi,
  workspaceId: string,
): Promise<Map<string, PluginUsageView>> {
  const result = await api.data.report({ workspace_id: workspaceId });
  const usageMap = new Map<string, PluginUsageView>();
  for (const item of result.plugins) {
    usageMap.set(item.plugin_id, item);
  }
  return usageMap;
}

/// 把占用统计合并到插件展示模型；没有统计时保留原值。
export function mergePluginUsage(
  model: PluginViewModel,
  usage: PluginUsageView | undefined,
): PluginViewModel {
  if (usage === undefined) {
    return model;
  }
  return {
    ...model,
    code_bytes: usage.code_bytes,
    data_bytes: usage.data_bytes,
  };
}

/// 拉取插件资源并按需关联运行实例、授权与占用数据。
export async function loadPluginModels(
  api: HostApi,
  workspaceId: string,
  options: LoadPluginOptions = {},
): Promise<PluginViewModel[]> {
  const bundle = await loadPluginModelsBundle(api, workspaceId, options);
  return bundle.models;
}
