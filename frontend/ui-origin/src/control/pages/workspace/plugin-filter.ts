// 控制中心插件搜索与筛选的纯前端过滤逻辑。

import type { PluginViewModel } from "@src/ui/plugin-model";

export type EnabledFilter = "all" | "enabled" | "disabled";

/// 插件列表筛选条件：关键词、来源与状态过滤。
export interface PluginFilterState {
  search: string;
  source: string;
  enabled: EnabledFilter;
}

// 按名称/标识搜索，按来源与启用状态过滤；不修改原数组。
export function filterPlugins(
  plugins: PluginViewModel[],
  filter: PluginFilterState,
): PluginViewModel[] {
  const query = filter.search.trim().toLowerCase();
  const result: PluginViewModel[] = [];
  for (const plugin of plugins) {
    if (filter.source !== "all" && plugin.source !== filter.source) {
      continue;
    }
    if (filter.enabled === "enabled" && !plugin.enabled) {
      continue;
    }
    if (filter.enabled === "disabled" && plugin.enabled) {
      continue;
    }
    if (query.length > 0) {
      const titleMatched = plugin.title.toLowerCase().includes(query);
      const idMatched = plugin.plugin_id.toLowerCase().includes(query);
      const nameMatched = plugin.plugin_name.toLowerCase().includes(query);
      if (!titleMatched && !idMatched && !nameMatched) {
        continue;
      }
    }
    result.push(plugin);
  }
  return result;
}

// 收集插件列表里出现的来源集合，供来源下拉框展示。
export function collectPluginSources(plugins: PluginViewModel[]): string[] {
  const sources = new Set<string>();
  for (const plugin of plugins) {
    sources.add(plugin.source);
  }
  return Array.from(sources).sort();
}
