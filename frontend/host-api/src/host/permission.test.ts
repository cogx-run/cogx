// 宿主 API 客户端单元测试：校验参数映射与返回值解包。

import { describe, expect, test } from "bun:test";
import type { AuthRecord } from "@shared/types/AuthRecord";
import type { NetworkPermission } from "@shared/types/NetworkPermission";
import { createHostApi } from "@host-api/host";
import { createFakeTransport } from "@host-api/host/test-support";

describe("createHostApi", () => {
  // 覆盖：权限查询、合并更新（网络、目录、配额）与目录浏览。
  test("权限与目录方法参数与返回值", async () => {
    const record: AuthRecord = {
      network: ["api.example.com"],
      workspace: { read: ["notes"], write: [] },
      quota_mb: 512,
    };
    const networkItem: NetworkPermission = { host: "api.example.com", reason: "拉取数据" };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "permission.get") {
        return {
          record,
          declared: {
            network: [networkItem],
            workspace: [{ access: "read", reason: "读取笔记" }],
          },
        };
      }
      if (method === "permission.update") {
        return { record };
      }
      if (method === "permission.list_dirs") {
        return { dirs: ["notes/sub"] };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    expect(await api.permissionGet("w-00", "local.alpha")).toEqual({
      record,
      declared: {
        network: [networkItem],
        workspace: [{ access: "read", reason: "读取笔记" }],
      },
    });
    expect(
      await api.permissionUpdate("w-00", "local.alpha", {
        network: { host: "api.example.com", allowed: true },
      }),
    ).toEqual(record);
    expect(
      await api.permissionUpdate("w-00", "local.alpha", {
        workspace: { access: "read", path: "notes", allowed: true },
      }),
    ).toEqual(record);
    expect(await api.permissionUpdate("w-00", "local.alpha", { quota_mb: 512 })).toEqual(record);
    expect(await api.permissionListDirs("w-00", "notes")).toEqual(["notes/sub"]);
    await api.permissionOpenCenter("w-00", "local.alpha");

    expect(calls[0]).toEqual({
      method: "permission.get",
      params: { workspace_id: "w-00", plugin_id: "local.alpha" },
    });
    expect(calls[1]).toEqual({
      method: "permission.update",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        network: { host: "api.example.com", allowed: true },
      },
    });
    expect(calls[2]).toEqual({
      method: "permission.update",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        workspace: { access: "read", path: "notes", allowed: true },
      },
    });
    expect(calls[3]).toEqual({
      method: "permission.update",
      params: { workspace_id: "w-00", plugin_id: "local.alpha", quota_mb: 512 },
    });
    expect(calls[4]).toEqual({
      method: "permission.list_dirs",
      params: { workspace_id: "w-00", path: "notes" },
    });
    expect(calls[5]).toEqual({
      method: "permission.open_center",
      params: { workspace_id: "w-00", plugin_id: "local.alpha" },
    });
  });
});
