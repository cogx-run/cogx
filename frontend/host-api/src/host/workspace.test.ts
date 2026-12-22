// 宿主 API 客户端单元测试：校验参数映射与返回值解包。

import { describe, expect, test } from "bun:test";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import { createHostApi } from "@host-api/host";
import { createFakeTransport } from "@host-api/host/test-support";

describe("createHostApi", () => {
  // 覆盖：工作区列表、登记、合并更新、打开、关闭与清理的参数和返回解包。
  test("工作区方法参数与返回值", async () => {
    const workspace: WorkspaceView = {
      workspace_id: "w-00",
      name: "demo",
      path: "/tmp/demo",
      last_opened_at: null,
      open_on_startup: false,
      open: false,
      theme_color: "#0ea5e9",
      missing: false,
      plugin_count: 0,
      plugin_titles: [],
      clear_auth_on_update: true,
      external_editor: "vscode",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.list") {
        return { workspaces: [workspace] };
      }
      if (method === "workspace.cleanup") {
        return { freed_bytes: 12, plugin_count: 0 };
      }
      return { workspace: { ...workspace, open: method === "workspace.open" } };
    });
    const api = createHostApi(transport);
    expect(await api.workspaceList()).toEqual([workspace]);
    expect(await api.workspaceRegister("/tmp/demo", "demo", true)).toMatchObject({ name: "demo" });
    expect(await api.workspaceRegister("/tmp/demo")).toMatchObject({ name: "demo" });
    expect(await api.workspaceOpen("w-00")).toMatchObject({ open: true });
    expect(await api.workspaceClose("w-00")).toMatchObject({ open: false });
    expect(
      await api.workspaceUpdate("w-00", {
        name: "renamed",
        open_on_startup: true,
        clear_auth_on_update: false,
        external_editor: "cursor",
      }),
    ).toMatchObject({ workspace_id: "w-00" });
    expect(await api.workspaceCleanup("w-00", "config", "local.demo")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
    });
    expect(await api.workspaceCleanup("w-00", "all")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
    });
    expect(calls[0]).toEqual({ method: "workspace.list", params: {} });
    expect(calls[1]).toEqual({
      method: "workspace.register",
      params: { path: "/tmp/demo", name: "demo", open_on_startup: true },
    });
    expect(calls[2]).toEqual({
      method: "workspace.register",
      params: { path: "/tmp/demo", open_on_startup: false },
    });
    expect(calls[3]).toEqual({ method: "workspace.open", params: { workspace_id: "w-00" } });
    expect(calls[4]).toEqual({ method: "workspace.close", params: { workspace_id: "w-00" } });
    expect(calls[5]).toEqual({
      method: "workspace.update",
      params: {
        workspace_id: "w-00",
        name: "renamed",
        open_on_startup: true,
        clear_auth_on_update: false,
        external_editor: "cursor",
      },
    });
    expect(calls[6]).toEqual({
      method: "workspace.cleanup",
      params: { workspace_id: "w-00", target: "config", plugin_id: "local.demo" },
    });
    expect(calls[7]).toEqual({
      method: "workspace.cleanup",
      params: { workspace_id: "w-00", target: "all" },
    });
  });
});
