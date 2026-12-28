// 工作区域与数据管理域单元测试：校验方法名、对象参数、snake_case 字段与原始响应。

import { describe, expect, test } from "bun:test";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("workspace 与 data 域", () => {
  // 覆盖：工作区列表、详情、登记、合并更新、开关、删除、移动、排序与外部打开。
  test("工作区方法参数与返回值", async () => {
    const workspace: WorkspaceView = {
      workspace_id: "w-00",
      name: "demo",
      path: "/tmp/demo",
      last_opened_at: null,
      open_on_startup: false,
      open: false,
      missing: false,
      preferences: {
        clear_auth_on_update: true,
        open_with: ["explorer", "vscode"],
        keep_tabs_on_close: false,
        theme: "",
        theme_schedule: { enabled: false, rules: [] },
        wallpapers: [],
      },
      has_private_plugins: false,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.list") {
        return {
          workspaces: [workspace],
          page: 1,
          page_size: 30,
          total: 1,
          has_more: false,
        };
      }
      if (method === "workspace.reorder") {
        return {
          workspaces: [workspace],
          page: 1,
          page_size: 1,
          total: 1,
          has_more: false,
        };
      }
      if (method === "workspace.delete" || method === "workspace.open_dir") {
        return { ok: true };
      }
      return { workspace: { ...workspace, open: method === "workspace.open" } };
    });
    const api = createHostApi(transport);
    expect(await api.workspace.list()).toEqual({
      workspaces: [workspace],
      page: 1,
      page_size: 30,
      total: 1,
      has_more: false,
    });
    expect(await api.workspace.detail({ workspace_id: "w-00" })).toMatchObject({
      workspace: { workspace_id: "w-00" },
    });
    expect(
      await api.workspace.create({ path: "/tmp/demo", name: "demo", open_on_startup: true }),
    ).toMatchObject({ workspace: { name: "demo" } });
    expect(await api.workspace.create({ path: "/tmp/demo" })).toMatchObject({
      workspace: { name: "demo" },
    });
    expect(await api.workspace.set({ workspace_id: "w-00", name: "renamed" })).toMatchObject({
      workspace: { workspace_id: "w-00" },
    });
    expect(await api.workspace.open({ workspace_id: "w-00" })).toMatchObject({
      workspace: { open: true },
    });
    expect(await api.workspace.close({ workspace_id: "w-00" })).toMatchObject({
      workspace: { open: false },
    });
    expect(await api.workspace.delete({ workspace_id: "w-00" })).toEqual({ ok: true });
    expect(await api.workspace.move({ workspace_id: "w-00", path: "/tmp/moved" })).toMatchObject({
      workspace: { workspace_id: "w-00" },
    });
    expect(
      await api.workspace.relocate({ workspace_id: "w-00", path: "/tmp/relocated" }),
    ).toMatchObject({ workspace: { workspace_id: "w-00" } });
    expect(await api.workspace.reorder({ workspace_ids: ["w-00"] })).toEqual({
      workspaces: [workspace],
      page: 1,
      page_size: 1,
      total: 1,
      has_more: false,
    });
    expect(await api.workspace.open_dir({ workspace_id: "w-00" })).toEqual({ ok: true });
    expect(calls).toEqual([
      { method: "workspace.list", params: {} },
      { method: "workspace.detail", params: { workspace_id: "w-00" } },
      {
        method: "workspace.create",
        params: { path: "/tmp/demo", name: "demo", open_on_startup: true },
      },
      { method: "workspace.create", params: { path: "/tmp/demo" } },
      { method: "workspace.set", params: { workspace_id: "w-00", name: "renamed" } },
      { method: "workspace.open", params: { workspace_id: "w-00" } },
      { method: "workspace.close", params: { workspace_id: "w-00" } },
      { method: "workspace.delete", params: { workspace_id: "w-00" } },
      { method: "workspace.move", params: { workspace_id: "w-00", path: "/tmp/moved" } },
      { method: "workspace.relocate", params: { workspace_id: "w-00", path: "/tmp/relocated" } },
      { method: "workspace.reorder", params: { workspace_ids: ["w-00"] } },
      { method: "workspace.open_dir", params: { workspace_id: "w-00" } },
    ]);
  });

  // 覆盖：文件列表列目录与只读预览的必填入参、返回结构与截断标记。
  test("工作区文件方法参数与返回值", async () => {
    const entries = [
      { path: ".hidden", name: ".hidden", is_directory: true, size: null, modified: null },
      { path: "readme.md", name: "readme.md", is_directory: false, size: 5, modified: 2 },
    ];
    const listResult = { entries, truncated: false };
    const preview = { kind: "text" as const, content: "hello", size: 5 };
    const searchResult = {
      hits: [
        {
          path: "readme.md",
          name: "readme.md",
          kind: "content" as const,
          line: 1,
          snippet: "hello",
        },
      ],
      truncated: false,
    };
    const tabsResult = {
      tabs: [
        {
          tab_id: "file:readme.md",
          kind: "file" as const,
          title: "readme.md",
          path: "readme.md",
          plugin_id: null,
          preset_id: null,
          renderer: "builtin.preview",
          editable: false,
        },
      ],
      active_tab_id: "file:readme.md",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.files.list") {
        return listResult;
      }
      if (method === "workspace.files.search") {
        return searchResult;
      }
      if (method === "workspace.files.read") {
        return preview;
      }
      return tabsResult;
    });
    const api = createHostApi(transport);
    expect(await api.workspace.files.list({ path: "" })).toEqual(listResult);
    expect(await api.workspace.files.list({ path: ".hidden" })).toEqual(listResult);
    expect(await api.workspace.files.read({ path: "readme.md" })).toEqual(preview);
    expect(await api.workspace.files.search({ query: "hello" })).toEqual(searchResult);
    expect(await api.workspace.files.open({ path: "readme.md" })).toEqual(tabsResult);
    expect(await api.workspace.tabs.list({ workspace_id: "w-00" })).toEqual(tabsResult);
    expect(
      await api.workspace.tabs.activate({ workspace_id: "w-00", tab_id: "file:readme.md" }),
    ).toEqual(tabsResult);
    expect(
      await api.workspace.tabs.close({ workspace_id: "w-00", tab_id: "file:readme.md" }),
    ).toEqual(tabsResult);
    expect(
      await api.workspace.tabs.reorder({ workspace_id: "w-00", tab_ids: ["file:readme.md"] }),
    ).toEqual(tabsResult);
    expect(await api.workspace.tabs.close_all({ workspace_id: "w-00" })).toEqual(tabsResult);
    expect(calls).toEqual([
      { method: "workspace.files.list", params: { path: "" } },
      { method: "workspace.files.list", params: { path: ".hidden" } },
      { method: "workspace.files.read", params: { path: "readme.md" } },
      { method: "workspace.files.search", params: { query: "hello" } },
      { method: "workspace.files.open", params: { path: "readme.md" } },
      { method: "workspace.tabs.list", params: { workspace_id: "w-00" } },
      {
        method: "workspace.tabs.activate",
        params: { workspace_id: "w-00", tab_id: "file:readme.md" },
      },
      {
        method: "workspace.tabs.close",
        params: { workspace_id: "w-00", tab_id: "file:readme.md" },
      },
      {
        method: "workspace.tabs.reorder",
        params: { workspace_id: "w-00", tab_ids: ["file:readme.md"] },
      },
      { method: "workspace.tabs.close_all", params: { workspace_id: "w-00" } },
    ]);
  });

  // 覆盖：数据报告、残留扫描、清理与站点数据清除的参数和原始响应。
  test("数据管理方法参数与返回值", async () => {
    const report = {
      workspace_id: "w-00",
      plugins: [],
      cogx_memory_bytes: null,
      collected_at: 1,
    };
    const residual = {
      workspace_id: "w-00",
      entries: [],
      theme_backups: [],
      collected_at: 1,
    };
    const cleanup = { freed_bytes: 12, plugin_count: 0, theme_backup_count: 0 };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "data.report") {
        return { report };
      }
      if (method === "data.residuals") {
        return { report: residual, page: 1, page_size: 30, total: 0, has_more: false };
      }
      if (method === "data.cleanup") {
        return cleanup;
      }
      if (method === "data.clear_site_data") {
        return { cleared: true };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.data.report({ workspace_id: "w-00" })).toEqual({ report });
    expect(await api.data.report({ workspace_id: "w-00", record_usage: true })).toEqual({
      report,
    });
    expect(await api.data.residuals({ workspace_id: "w-00" })).toEqual({
      report: residual,
      page: 1,
      page_size: 30,
      total: 0,
      has_more: false,
    });
    expect(
      await api.data.cleanup({ workspace_id: "w-00", target: "config", plugin_id: "local.demo" }),
    ).toEqual(cleanup);
    expect(await api.data.cleanup({ workspace_id: "w-00", target: "all" })).toEqual(cleanup);
    expect(
      await api.data.clear_site_data({ workspace_id: "w-00", plugin_id: "local.demo" }),
    ).toEqual({ cleared: true });
    expect(calls).toEqual([
      { method: "data.report", params: { workspace_id: "w-00" } },
      { method: "data.report", params: { workspace_id: "w-00", record_usage: true } },
      { method: "data.residuals", params: { workspace_id: "w-00" } },
      {
        method: "data.cleanup",
        params: { workspace_id: "w-00", target: "config", plugin_id: "local.demo" },
      },
      { method: "data.cleanup", params: { workspace_id: "w-00", target: "all" } },
      {
        method: "data.clear_site_data",
        params: { workspace_id: "w-00", plugin_id: "local.demo" },
      },
    ]);
  });
});
