// 工作区标签页模块单元测试：Rust 结果解析、工作区过滤与推送载荷校验。

import { describe, expect, test } from "bun:test";
import { pushPresetFocusId } from "@src/pages/workspace/active-view";
import {
  parseWorkspaceTab,
  parseWorkspaceTabsPush,
  parseWorkspaceTabsResult,
} from "@src/pages/workspace/workspace-tabs";

const FILE_TAB = {
  tab_id: "file:readme.md",
  kind: "file",
  title: "readme.md",
  path: "readme.md",
  plugin_id: null,
  preset_id: null,
  renderer: "builtin.preview",
  editable: false,
};

describe("tab.changed", () => {
  // 覆盖：合法标签解析为强类型视图，缺关键字段或未知类型被丢弃。
  test("parses tab views and drops invalid entries", () => {
    const parsed = parseWorkspaceTab(FILE_TAB);
    expect(parsed).toEqual({
      tab_id: "file:readme.md",
      kind: "file",
      title: "readme.md",
      path: "readme.md",
      plugin_id: null,
      preset_id: null,
      renderer: "builtin.preview",
      editable: false,
    });
    if (parsed === null) {
      throw new Error("valid file tab should parse");
    }
    expect(parseWorkspaceTab({ tab_id: "file:x", kind: "unknown" })).toBeNull();
    expect(parseWorkspaceTab({ kind: "file", renderer: "builtin.preview" })).toBeNull();
    expect(parseWorkspaceTab("bad")).toBeNull();
  });

  // 覆盖：列表结果只保留合法标签，缺失激活项返回 null。
  test("parses tabs result", () => {
    const parsedTab = parseWorkspaceTab(FILE_TAB);
    if (parsedTab === null) {
      throw new Error("valid file tab should parse");
    }
    expect(
      parseWorkspaceTabsResult({
        items: [FILE_TAB, { tab_id: "bad" }],
        active_tab_id: "file:readme.md",
      }),
    ).toEqual({
      items: [parsedTab],
      active_tab_id: "file:readme.md",
    });
    expect(parseWorkspaceTabsResult({ items: "bad" })).toEqual({
      items: [],
      active_tab_id: null,
    });
  });

  // 覆盖：推送载荷按 workspace_id 过滤，匹配时解析标签快照。
  test("filters push payload by workspace", () => {
    const parsedTab = parseWorkspaceTab(FILE_TAB);
    if (parsedTab === null) {
      throw new Error("valid file tab should parse");
    }
    const payload = {
      workspace_id: "w-00",
      tabs: [FILE_TAB],
      active_tab_id: "file:readme.md",
    };
    expect(parseWorkspaceTabsPush(payload, "w-00")).toEqual({
      items: [parsedTab],
      active_tab_id: "file:readme.md",
    });
    expect(parseWorkspaceTabsPush(payload, "w-01")).toBeNull();
    expect(parseWorkspaceTabsPush(null, "w-00")).toBeNull();
  });

  // 覆盖：preset-focus 只接受当前工作区的非空预设标识。
  test("parses preset focus push", () => {
    expect(pushPresetFocusId({ workspace_id: "w-00", preset_id: "p-00" }, "w-00")).toBe("p-00");
    expect(pushPresetFocusId({ workspace_id: "w-01", preset_id: "p-00" }, "w-00")).toBeNull();
    expect(pushPresetFocusId({ workspace_id: "w-00", preset_id: "" }, "w-00")).toBeNull();
    expect(pushPresetFocusId(null, "w-00")).toBeNull();
  });
});
