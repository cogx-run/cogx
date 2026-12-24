// 插件搜索与筛选纯前端逻辑的单元测试。

import { describe, expect, test } from "bun:test";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { collectPluginSources, filterPlugins } from "@src/control/pages/workspace/plugin-filter";

// 构造测试插件视图。
function makePlugin(
  overrides: Partial<PluginViewModel> & { plugin_id: string; title: string },
): PluginViewModel {
  return {
    plugin_id: overrides.plugin_id,
    source: overrides.source ?? "local",
    plugin_name: overrides.plugin_name ?? overrides.plugin_id.split(".")[1] ?? "plugin",
    title: overrides.title,
    description: overrides.description ?? "",
    version: overrides.version ?? "1.0.0",
    icon: overrides.icon ?? null,
    icon_data_url: overrides.icon_data_url ?? null,
    default_mode: overrides.default_mode ?? "dock",
    is_weblet: overrides.is_weblet ?? false,
    navbar: overrides.navbar ?? false,
    configurable: overrides.configurable ?? false,
    open_with_workspace: overrides.open_with_workspace ?? false,
    authorized_network: overrides.authorized_network ?? false,
    authorized_workspace: overrides.authorized_workspace ?? false,
    code_bytes: overrides.code_bytes ?? 0,
    data_bytes: overrides.data_bytes ?? 0,
    installed: overrides.installed ?? true,
    favorited: overrides.favorited ?? true,
    enabled: overrides.enabled ?? true,
    auto_reload: overrides.auto_reload ?? false,
    running: overrides.running ?? false,
    running_mode: overrides.running_mode ?? null,
    running_preset_id: overrides.running_preset_id ?? null,
    state: overrides.state ?? null,
    domain: overrides.domain ?? "plugin.local.w-00.localhost",
    meta: overrides.meta ?? null,
    record: overrides.record ?? null,
    author: overrides.author ?? "",
    keywords: overrides.keywords ?? [],
  };
}

const plugins: PluginViewModel[] = [
  makePlugin({ plugin_id: "local.alpha", title: "Alpha 工具", enabled: true, source: "local" }),
  makePlugin({
    plugin_id: "local.beta",
    title: "Beta 笔记",
    enabled: false,
    favorited: false,
    source: "local",
  }),
];

describe("filterPlugins", () => {
  // 覆盖：按标题/标识/插件名搜索，按来源与启用状态过滤。
  test("组合筛选", () => {
    expect(filterPlugins(plugins, { search: "", source: "all", enabled: "all" })).toHaveLength(2);
    expect(filterPlugins(plugins, { search: "alpha", source: "all", enabled: "all" })).toEqual([
      plugins[0],
    ]);
    expect(filterPlugins(plugins, { search: "笔记", source: "all", enabled: "all" })).toEqual([
      plugins[1],
    ]);
    expect(filterPlugins(plugins, { search: "BETA", source: "all", enabled: "all" })).toEqual([
      plugins[1],
    ]);
    expect(filterPlugins(plugins, { search: "", source: "all", enabled: "enabled" })).toEqual([
      plugins[0],
    ]);
    expect(filterPlugins(plugins, { search: "", source: "all", enabled: "disabled" })).toEqual([
      plugins[1],
    ]);
    expect(filterPlugins(plugins, { search: "", source: "official", enabled: "all" })).toEqual([]);
  });

  // 覆盖：来源集合去重并排序。
  test("收集来源集合", () => {
    expect(collectPluginSources(plugins)).toEqual(["local"]);
    const mixed = [
      ...plugins,
      makePlugin({ plugin_id: "official.gamma", title: "Gamma", source: "official" }),
    ];
    expect(collectPluginSources(mixed)).toEqual(["local", "official"]);
  });
});
