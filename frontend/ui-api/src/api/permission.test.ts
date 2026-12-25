// 授权域单元测试：校验权限列表、读取、合并更新与目录浏览的方法名、参数与解包。

import { describe, expect, test } from "bun:test";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PermissionRecordView } from "@cogx/shared/types/PermissionRecordView";
import { createHostApi } from "@cogx/ui-api/host";
import { createFakeTransport } from "@cogx/ui-api/test-support";

describe("permission 域", () => {
  // 覆盖：权限列表、读取、合并更新（网络、目录、配额）与目录浏览。
  test("权限与目录方法参数与返回值", async () => {
    const record: AuthRecord = {
      network: ["api.example.com", "127.0.0.1:8080"],
      workspace: { read: ["notes"], write: [] },
      csp: { static: false },
      quota_mb: 512,
    };
    const recordItem: PermissionRecordView = { plugin_id: "local.alpha", record };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "permission.list") {
        return { records: [recordItem] };
      }
      if (method === "permission.detail" || method === "permission.set") {
        return { record };
      }
      if (method === "permission.list_dirs") {
        return { dirs: ["notes/sub"] };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    expect(await api.permission.list("w-00")).toEqual([recordItem]);
    expect(await api.permission.detail("w-00", "local.alpha")).toEqual(record);
    expect(
      await api.permission.set("w-00", "local.alpha", {
        network: { host: "api.example.com", allowed: true },
      }),
    ).toEqual(record);
    expect(
      await api.permission.set("w-00", "local.alpha", {
        workspace: { access: "read", path: "notes", allowed: true },
      }),
    ).toEqual(record);
    expect(await api.permission.set("w-00", "local.alpha", { csp: { static: true } })).toEqual(
      record,
    );
    expect(await api.permission.set("w-00", "local.alpha", { quota_mb: 512 })).toEqual(record);
    expect(await api.permission.listDirs("w-00", "notes")).toEqual(["notes/sub"]);

    expect(calls[0]).toEqual({
      method: "permission.list",
      params: { workspace_id: "w-00" },
    });
    expect(calls[1]).toEqual({
      method: "permission.detail",
      params: { workspace_id: "w-00", plugin_id: "local.alpha" },
    });
    expect(calls[2]).toEqual({
      method: "permission.set",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        network: { host: "api.example.com", allowed: true },
      },
    });
    expect(calls[3]).toEqual({
      method: "permission.set",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        workspace: { access: "read", path: "notes", allowed: true },
      },
    });
    expect(calls[4]).toEqual({
      method: "permission.set",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        csp: { static: true },
      },
    });
    expect(calls[5]).toEqual({
      method: "permission.set",
      params: { workspace_id: "w-00", plugin_id: "local.alpha", quota_mb: 512 },
    });
    expect(calls[6]).toEqual({
      method: "permission.list_dirs",
      params: { workspace_id: "w-00", path: "notes" },
    });
  });
});
