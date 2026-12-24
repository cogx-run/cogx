// 工作区域与数据管理域单元测试：校验方法名、snake_case 参数与返回值解包。

import { describe, expect, test } from "bun:test";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { createHostApi } from "@cogx/ui-api/host";
import { createFakeTransport } from "@cogx/ui-api/test-support";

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
        external_editor: "vscode",
        theme: "",
        theme_schedule: { enabled: false, rules: [] },
      },
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.list" || method === "workspace.reorder") {
        return { workspaces: [workspace] };
      }
      if (method === "data.cleanup") {
        return { freed_bytes: 12, plugin_count: 0, theme_backup_count: 0 };
      }
      if (method === "workspace.delete") {
        return { ok: true };
      }
      return { workspace: { ...workspace, open: method === "workspace.open" } };
    });
    const api = createHostApi(transport);
    expect(await api.workspace.list()).toEqual([workspace]);
    expect(await api.workspace.detail("w-00")).toMatchObject({ workspace_id: "w-00" });
    expect(await api.workspace.create("/tmp/demo", "demo", true)).toMatchObject({ name: "demo" });
    expect(await api.workspace.create("/tmp/demo")).toMatchObject({ name: "demo" });
    expect(await api.workspace.open("w-00")).toMatchObject({ open: true });
    expect(await api.workspace.close("w-00")).toMatchObject({ open: false });
    await api.workspace.delete("w-00");
    expect(await api.workspace.move("w-00", "/tmp/moved")).toMatchObject({ workspace_id: "w-00" });
    expect(await api.workspace.relocate("w-00", "/tmp/relocated")).toMatchObject({
      workspace_id: "w-00",
    });
    expect(await api.workspace.reorder(["w-00"])).toEqual([workspace]);
    await api.workspace.openDir("w-00");
    await api.workspace.openEditor("w-00");
    expect(
      await api.workspace.set("w-00", {
        name: "renamed",
        open_on_startup: true,
        clear_auth_on_update: false,
        external_editor: "cursor",
      }),
    ).toMatchObject({ workspace_id: "w-00" });
    expect(await api.data.cleanup("w-00", "config", "local.demo")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
      theme_backup_count: 0,
    });
    expect(await api.data.cleanup("w-00", "all")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
      theme_backup_count: 0,
    });
    expect(calls[0]).toEqual({ method: "workspace.list", params: {} });
    expect(calls[1]).toEqual({ method: "workspace.detail", params: { workspace_id: "w-00" } });
    expect(calls[2]).toEqual({
      method: "workspace.create",
      params: { path: "/tmp/demo", name: "demo", open_on_startup: true },
    });
    expect(calls[3]).toEqual({
      method: "workspace.create",
      params: { path: "/tmp/demo", open_on_startup: false },
    });
    expect(calls[4]).toEqual({ method: "workspace.open", params: { workspace_id: "w-00" } });
    expect(calls[5]).toEqual({ method: "workspace.close", params: { workspace_id: "w-00" } });
    expect(calls[6]).toEqual({ method: "workspace.delete", params: { workspace_id: "w-00" } });
    expect(calls[7]).toEqual({
      method: "workspace.move",
      params: { workspace_id: "w-00", path: "/tmp/moved" },
    });
    expect(calls[8]).toEqual({
      method: "workspace.relocate",
      params: { workspace_id: "w-00", path: "/tmp/relocated" },
    });
    expect(calls[9]).toEqual({
      method: "workspace.reorder",
      params: { workspace_ids: ["w-00"] },
    });
    expect(calls[10]).toEqual({ method: "workspace.open_dir", params: { workspace_id: "w-00" } });
    expect(calls[11]).toEqual({
      method: "workspace.open_editor",
      params: { workspace_id: "w-00" },
    });
    expect(calls[12]).toEqual({
      method: "workspace.set",
      params: {
        workspace_id: "w-00",
        name: "renamed",
        open_on_startup: true,
        clear_auth_on_update: false,
        external_editor: "cursor",
      },
    });
    expect(calls[13]).toEqual({
      method: "data.cleanup",
      params: { workspace_id: "w-00", target: "config", plugin_id: "local.demo" },
    });
    expect(calls[14]).toEqual({
      method: "data.cleanup",
      params: { workspace_id: "w-00", target: "all" },
    });
  });

  // 覆盖：数据报告、残留扫描与站点数据清除的方法名和解包。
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
      total_bytes: 0,
      collected_at: 1,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "data.report") {
        return { report };
      }
      if (method === "data.residuals") {
        return { report: residual };
      }
      if (method === "data.clear_site_data") {
        return { cleared: true };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.data.report("w-00")).toEqual(report);
    expect(await api.data.report("w-00", { recordUsage: true })).toEqual(report);
    expect(await api.data.residuals("w-00")).toEqual(residual);
    expect(await api.data.clearSiteData("w-00", "local.demo")).toBe(true);
    expect(calls).toEqual([
      { method: "data.report", params: { workspace_id: "w-00" } },
      { method: "data.report", params: { workspace_id: "w-00", record_usage: true } },
      { method: "data.residuals", params: { workspace_id: "w-00" } },
      { method: "data.clear_site_data", params: { workspace_id: "w-00", plugin_id: "local.demo" } },
    ]);
  });
});
