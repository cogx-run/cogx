// 插件搜索与筛选纯前端逻辑的单元测试。

import { describe, expect, test } from "bun:test";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { makePlugin } from "@src/test-support/fixtures";
import { collectPluginSources, filterPlugins } from "@src/control/pages/workspace/plugin-filter";

const plugins: PluginViewModel[] = [
  makePlugin("local.alpha", { title: "Alpha 工具", enabled: true, source: "local" }),
  makePlugin("local.beta", {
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
      makePlugin("official.gamma", { title: "Gamma", source: "official" }),
    ];
    expect(collectPluginSources(mixed)).toEqual(["local", "official"]);
  });
});
