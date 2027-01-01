// 插件坞数据模型单元测试：可见项过滤、独立排序、分类分组、标签归属与重排回写。

import { describe, expect, test } from "bun:test";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import { makeLauncher, makePlugin, makePreset } from "@src/test-support/fixtures";
import {
  buildAllDockEntries,
  buildDockEntries,
  buildDockItemsAfterReorder,
  dockCategoryOrder,
  dockEntryEffectiveCategory,
  dockEntryTags,
  filterDockEntriesByCategory,
  groupDockEntries,
  isDockLauncherAdded,
  reorderCategoryOrder,
  reorderDockEntries,
  resolveActiveDockGroup,
  sameDockCategory,
  withDockCategoryAdded,
  withDockCategoryRemoved,
  withDockEntryCategory,
  withDockEntryHidden,
  withDockLauncherAdded,
  withDockLauncherRemoved,
} from "@src/ui/dock-model";

// 构造默认插件坞配置，按需覆盖字段。
function makeDock(overrides: Partial<DockConfig> = {}): DockConfig {
  return {
    detached: false,
    edge: "left",
    items: [],
    hidden: [],
    transparent: true,
    titlebar: false,
    categories: [],
    category_order: ["plugin", "weblet", "preset", "launcher"],
    assignments: [],
    ...overrides,
  };
}

describe("dock-model", () => {
  // 覆盖：仅添加到工作区且启用的已安装插件可见；预设自动追加；未加入 dock.items 的程序启动器不显示；dock.items 优先。
  test("buildDockEntries orders by items and appends remaining", () => {
    const plugins = [
      makePlugin("local.dock", { title: "Dock" }),
      makePlugin("local.solo", {
        title: "Solo",
        default_mode: "solo",
        running: true,
        running_mode: "solo",
      }),
      makePlugin("local.off", { title: "Off", enabled: false }),
      makePlugin("local.missing", { title: "Missing", installed: false }),
      makePlugin("local.unfav", { title: "Unfav", added: false }),
    ];
    const presets = [makePreset("p-00", { name: "办公" }), makePreset("p-01", { name: "三分" })];
    const launchers = [
      makeLauncher("scan.aaa", { name: "编辑器", sources: ["start_menu"] }),
      makeLauncher("explorer", { name: "文件管理器", sources: ["builtin"], kind: "builtin" }),
    ];
    const entries = buildDockEntries(
      plugins,
      presets,
      launchers,
      [
        { kind: "preset", id: "p-01" },
        { kind: "plugin", id: "local.dock" },
      ],
      [],
    );
    expect(entries.map((entry) => entry.key)).toEqual([
      "preset:p-01",
      "plugin:local.dock",
      "plugin:local.solo",
      "preset:p-00",
    ]);
  });

  // 覆盖：程序启动器只有在 dock.items 明确列出时才显示，内置启动器同样需要主动加入。
  test("launchers require explicit dock items including builtin", () => {
    const launchers = [
      makeLauncher("scan.aaa", { name: "编辑器", sources: ["start_menu"] }),
      makeLauncher("explorer", { name: "文件管理器", sources: ["builtin"], kind: "builtin" }),
      makeLauncher("scan.unused", { name: "未添加" }),
    ];
    const entries = buildAllDockEntries([], [], launchers, [
      { kind: "launcher", id: "explorer" },
      { kind: "launcher", id: "scan.aaa" },
    ]);
    expect(entries.map((entry) => entry.key)).toEqual(["launcher:explorer", "launcher:scan.aaa"]);
    expect(
      buildAllDockEntries([], [], launchers, [{ kind: "launcher", id: "scan.missing" }]),
    ).toEqual([]);
  });

  // 覆盖：添加程序启动器写入排序并清除隐藏；重复添加不重复写入；移出时同步清理隐藏与分类归属。
  test("withDockLauncherAdded and withDockLauncherRemoved manage dock membership", () => {
    const config = makeDock({
      items: [{ kind: "plugin", id: "local.a" }],
      hidden: [{ kind: "launcher", id: "scan.app" }],
      categories: [{ category_id: "custom.work", name: "工作" }],
      assignments: [{ item: { kind: "launcher", id: "scan.app" }, category_id: "custom.work" }],
    });
    expect(isDockLauncherAdded(config, "scan.app")).toBe(false);
    const added = withDockLauncherAdded(config, "scan.app");
    expect(isDockLauncherAdded(added, "scan.app")).toBe(true);
    expect(added.items).toEqual([
      { kind: "plugin", id: "local.a" },
      { kind: "launcher", id: "scan.app" },
    ]);
    expect(added.hidden).toEqual([]);
    expect(added.assignments).toHaveLength(1);
    expect(withDockLauncherAdded(added, "scan.app").items).toHaveLength(2);
    const removed = withDockLauncherRemoved(added, "scan.app");
    expect(isDockLauncherAdded(removed, "scan.app")).toBe(false);
    expect(removed.items).toEqual([{ kind: "plugin", id: "local.a" }]);
    expect(removed.hidden).toEqual([]);
    expect(removed.assignments).toEqual([]);
  });

  // 覆盖：重排后写回完整排序，未在当前可见集合里的旧项保留在末尾。
  test("buildDockItemsAfterReorder keeps hidden items tail", () => {
    const plugins = [makePlugin("local.a", { title: "A" }), makePlugin("local.b", { title: "B" })];
    const presets = [makePreset("p-00", { name: "P" })];
    const entries = buildDockEntries(plugins, presets, [], []);
    const reordered = [entries[2], entries[0], entries[1]];
    const items = buildDockItemsAfterReorder(reordered ?? [], [
      { kind: "plugin", id: "local.hidden" },
    ]);
    expect(items).toEqual([
      { kind: "preset", id: "p-00" },
      { kind: "plugin", id: "local.a" },
      { kind: "plugin", id: "local.b" },
      { kind: "plugin", id: "local.hidden" },
    ]);
  });

  // 覆盖：拖拽排序把源条目移动到目标位置，相同键或未知键返回 null。
  test("reorderDockEntries moves source onto target", () => {
    const plugins = [
      makePlugin("local.a", { title: "A" }),
      makePlugin("local.b", { title: "B" }),
      makePlugin("local.c", { title: "C" }),
    ];
    const entries = buildDockEntries(plugins, [], [], []);
    expect(
      reorderDockEntries(entries, "plugin:local.c", "plugin:local.a")?.map((e) => e.key),
    ).toEqual(["plugin:local.c", "plugin:local.a", "plugin:local.b"]);
    expect(
      reorderDockEntries(entries, "plugin:local.a", "plugin:local.c")?.map((e) => e.key),
    ).toEqual(["plugin:local.b", "plugin:local.c", "plugin:local.a"]);
    expect(reorderDockEntries(entries, "plugin:local.a", "plugin:local.a")).toBeNull();
    expect(reorderDockEntries(entries, "missing", "plugin:local.a")).toBeNull();
    expect(reorderDockEntries(entries, "plugin:local.a", "missing")).toBeNull();
  });

  // 覆盖：Weblet 插件默认归 Weblet 分类，不会落入程序启动器分类，也不同分类拖拽。
  test("weblet plugin stays in weblet category, never launcher", () => {
    const plugins = [
      makePlugin("local.web", { title: "W", is_weblet: true }),
      makePlugin("local.a", { title: "A" }),
    ];
    const launchers = [makeLauncher("scan.app", { name: "App", sources: ["start_menu"] })];
    const entries = buildAllDockEntries(plugins, [], launchers, [
      { kind: "launcher", id: "scan.app" },
    ]);
    const config = makeDock();
    expect(
      filterDockEntriesByCategory(entries, "weblet", config).map((entry) => entry.key),
    ).toEqual(["plugin:local.web"]);
    expect(
      filterDockEntriesByCategory(entries, "launcher", config).map((entry) => entry.key),
    ).toEqual(["launcher:scan.app"]);
    const weblet = entries.find((entry) => entry.key === "plugin:local.web");
    const launcher = entries.find((entry) => entry.key === "launcher:scan.app");
    expect(weblet).toBeDefined();
    expect(launcher).toBeDefined();
    if (weblet !== undefined && launcher !== undefined) {
      expect(sameDockCategory(config, weblet, launcher)).toBe(false);
    }
  });

  // 覆盖：隐藏集合里的条目从可见插件坞中剔除，但全部入口列表仍保留。
  test("buildDockEntries filters hidden items", () => {
    const plugins = [makePlugin("local.a", { title: "A" }), makePlugin("local.b", { title: "B" })];
    const hidden = [{ kind: "plugin" as const, id: "local.a" }];
    const visible = buildDockEntries(plugins, [], [], [], hidden);
    expect(visible.map((entry) => entry.key)).toEqual(["plugin:local.b"]);
    const all = buildAllDockEntries(plugins, [], [], []);
    expect(all.map((entry) => entry.key)).toEqual(["plugin:local.a", "plugin:local.b"]);
  });

  // 覆盖：按分类标签顺序分组，自定义分类独占（条目从默认分类移出），Weblet 与普通插件分开，隐藏条目不出现在插件坞。
  test("groupDockEntries follows category order and excludes hidden", () => {
    const plugins = [
      makePlugin("local.a", { title: "A" }),
      makePlugin("local.web", { title: "W", is_weblet: true }),
      makePlugin("local.hide", { title: "H" }),
    ];
    const presets = [makePreset("p-00", { name: "P" })];
    const launchers = [makeLauncher("scan.app", { name: "App", sources: ["start_menu"] })];
    const config = makeDock({
      categories: [{ category_id: "custom.work", name: "工作" }],
      category_order: ["custom.work", "launcher", "plugin", "weblet", "preset"],
      assignments: [{ item: { kind: "plugin", id: "local.a" }, category_id: "custom.work" }],
      hidden: [{ kind: "plugin", id: "local.hide" }],
    });
    const entries = buildDockEntries(
      plugins,
      presets,
      launchers,
      [{ kind: "launcher", id: "scan.app" }],
      config.hidden,
    );
    const groups = groupDockEntries(entries, config);
    expect(groups.map((group) => group.categoryId)).toEqual([
      "custom.work",
      "launcher",
      "weblet",
      "preset",
    ]);
    expect(groups[0]?.entries.map((entry) => entry.key)).toEqual(["plugin:local.a"]);
    expect(groups[1]?.entries.map((entry) => entry.key)).toEqual(["launcher:scan.app"]);
    expect(groups[2]?.entries.map((entry) => entry.key)).toEqual(["plugin:local.web"]);
    expect(groups[3]?.entries.map((entry) => entry.key)).toEqual(["preset:p-00"]);
  });

  // 覆盖：分类筛选单选独占，隐藏条目不属于任何分类；旧数据里的 hidden 分类标识被忽略。
  test("filterDockEntriesByCategory uses exclusive categories and excludes hidden", () => {
    const plugins = [makePlugin("local.a", { title: "A" }), makePlugin("local.b", { title: "B" })];
    const config = makeDock({
      categories: [{ category_id: "custom.work", name: "工作" }],
      category_order: ["hidden", "preset", "plugin"],
      assignments: [{ item: { kind: "plugin", id: "local.a" }, category_id: "custom.work" }],
      hidden: [{ kind: "plugin", id: "local.b" }],
    });
    expect(dockCategoryOrder(config)).toEqual([
      "preset",
      "plugin",
      "weblet",
      "launcher",
      "custom.work",
    ]);
    const entries = buildAllDockEntries(plugins, [], [], []);
    expect(filterDockEntriesByCategory(entries, "plugin", config)).toEqual([]);
    expect(
      filterDockEntriesByCategory(entries, "custom.work", config).map((entry) => entry.key),
    ).toEqual(["plugin:local.a"]);
    expect(filterDockEntriesByCategory(entries, "hidden", config)).toEqual([]);
  });

  // 覆盖：分类归属单选独占且可清除回默认分类，隐藏为独立开关，删除分类同步清理归属与顺序。
  test("withDockEntryCategory, withDockEntryHidden and withDockCategoryRemoved update config", () => {
    const entries = buildAllDockEntries([makePlugin("local.a", { title: "A" })], [], [], []);
    const entry = entries[0]!;
    let config = withDockCategoryAdded(makeDock(), {
      category_id: "custom.work",
      name: "工作",
    });
    expect(config.category_order).toEqual([
      "plugin",
      "weblet",
      "preset",
      "launcher",
      "custom.work",
    ]);
    config = withDockEntryCategory(config, entry, "custom.work");
    expect(config.assignments).toHaveLength(1);
    expect(dockEntryEffectiveCategory(config, entry)).toBe("custom.work");
    config = withDockEntryCategory(config, entry, null);
    expect(config.assignments).toHaveLength(0);
    expect(dockEntryEffectiveCategory(config, entry)).toBe("plugin");
    config = withDockEntryHidden(config, entry, true);
    expect(config.hidden).toEqual([{ kind: "plugin", id: "local.a" }]);
    expect(dockEntryEffectiveCategory(config, entry)).toBe("plugin");
    config = withDockEntryHidden(config, entry, false);
    expect(config.hidden).toHaveLength(0);
    config = withDockCategoryRemoved(config, "custom.work");
    expect(config.categories).toHaveLength(0);
    expect(dockCategoryOrder(config)).toEqual(["plugin", "weblet", "preset", "launcher"]);
  });

  // 覆盖：激活分类仍存在时保持选中，分类消失或未选择时回退到第一个非空分类，没有分组返回 null。
  test("resolveActiveDockGroup keeps selection and falls back to first non-empty group", () => {
    const plugins = [
      makePlugin("local.a", { title: "A" }),
      makePlugin("local.web", { title: "W", is_weblet: true }),
    ];
    const config = makeDock({ category_order: ["plugin", "weblet", "preset", "launcher"] });
    const entries = buildDockEntries(plugins, [], [], []);
    const groups = groupDockEntries(entries, config);
    expect(groups.map((group) => group.categoryId)).toEqual(["plugin", "weblet"]);
    expect(resolveActiveDockGroup(groups, "weblet")?.categoryId).toBe("weblet");
    expect(resolveActiveDockGroup(groups, null)?.categoryId).toBe("plugin");
    // 选中分类下条目被隐藏后该分类不再非空，回退到第一个非空分类。
    expect(resolveActiveDockGroup(groups, "preset")?.categoryId).toBe("plugin");
    expect(resolveActiveDockGroup([], "plugin")).toBeNull();
  });

  // 覆盖：分类标签拖拽排序与非法输入处理。
  test("reorderCategoryOrder moves tags", () => {
    expect(reorderCategoryOrder(["a", "b", "c"], "c", "a")).toEqual(["c", "a", "b"]);
    expect(reorderCategoryOrder(["a", "b", "c"], "a", "a")).toBeNull();
    expect(reorderCategoryOrder(["a", "b", "c"], "x", "a")).toBeNull();
  });

  // 覆盖：卡片仅显示运行中标签，形态固定显示当前/默认模式，预设与 Weblet 标签保留；程序启动器无标签。
  test("dockEntryTags summarizes plugin and preset state", () => {
    const running = makePlugin("local.run", {
      running: true,
      state: "ready",
      running_mode: "dock",
      running_preset_id: "p-00",
      is_weblet: true,
      default_mode: "solo",
    });
    const loading = makePlugin("local.loading", {
      running: true,
      state: "loading",
      running_mode: "solo",
    });
    const idle = makePlugin("local.idle", { default_mode: "solo" });
    const entries = buildDockEntries([running, loading, idle], [], [], []);
    expect(dockEntryTags(entries[0]!, "办公")).toEqual([
      { kind: "running" },
      { kind: "mode", mode: "dock" },
      { kind: "preset", presetName: "办公" },
      { kind: "weblet" },
    ]);
    expect(dockEntryTags(entries[1]!)).toEqual([
      { kind: "running" },
      { kind: "mode", mode: "solo" },
    ]);
    expect(dockEntryTags(entries[2]!)).toEqual([{ kind: "mode", mode: "solo" }]);
    const presetEntries = buildDockEntries(
      [],
      [
        makePreset("p-00", { running: true, mode: "solo", running_place: "embedded" }),
        makePreset("p-01", { running: true, mode: "dock", running_place: "wallpaper" }),
        makePreset("p-02", { running: false, mode: "solo" }),
      ],
      [],
      [],
    );
    expect(dockEntryTags(presetEntries[0]!)).toEqual([
      { kind: "preset" },
      { kind: "running" },
      { kind: "mode", mode: "dock" },
    ]);
    expect(dockEntryTags(presetEntries[1]!)).toEqual([
      { kind: "preset" },
      { kind: "running" },
      { kind: "mode", mode: "wallpaper" },
    ]);
    expect(dockEntryTags(presetEntries[2]!)).toEqual([
      { kind: "preset" },
      { kind: "mode", mode: "solo" },
    ]);
    const launcherEntries = buildDockEntries(
      [],
      [],
      [makeLauncher("scan.app")],
      [{ kind: "launcher", id: "scan.app" }],
    );
    expect(dockEntryTags(launcherEntries[0]!)).toEqual([]);
  });
});
