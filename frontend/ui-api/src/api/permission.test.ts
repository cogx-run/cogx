// 授权域单元测试：校验权限列表、读取、合并更新与目录浏览的方法名、参数与原始响应。

import { describe, expect, test } from "bun:test";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PermissionRecordView } from "@cogx/shared/types/PermissionRecordView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("permission 域", () => {
  // 覆盖：权限列表、读取、合并更新（网络、目录、CSP、配额）与目录浏览。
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
        return { records: [recordItem], page: 1, page_size: 30, total: 1, has_more: false };
      }
      if (method === "permission.detail" || method === "permission.set") {
        return { record };
      }
      if (method === "permission.list_dirs") {
        return { dirs: ["notes/sub"] };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.permission.list({ workspace_id: "w-00" })).toEqual({
      records: [recordItem],
      page: 1,
      page_size: 30,
      total: 1,
      has_more: false,
    });
    expect(await api.permission.detail({ workspace_id: "w-00", plugin_id: "local.alpha" })).toEqual(
      { record },
    );
    expect(
      await api.permission.set({
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        network: { host: "api.example.com", allowed: true },
      }),
    ).toEqual({ record });
    expect(
      await api.permission.set({
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        workspace: { access: "read", path: "notes", allowed: true },
      }),
    ).toEqual({ record });
    expect(
      await api.permission.set({
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        csp: { static: true },
      }),
    ).toEqual({ record });
    expect(
      await api.permission.set({
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        quota_mb: 512,
      }),
    ).toEqual({ record });
    expect(await api.permission.list_dirs({ workspace_id: "w-00", path: "notes" })).toEqual({
      dirs: ["notes/sub"],
    });
    expect(await api.permission.list_dirs({ workspace_id: "w-00" })).toEqual({
      dirs: ["notes/sub"],
    });
    expect(calls).toEqual([
      { method: "permission.list", params: { workspace_id: "w-00" } },
      { method: "permission.detail", params: { workspace_id: "w-00", plugin_id: "local.alpha" } },
      {
        method: "permission.set",
        params: {
          workspace_id: "w-00",
          plugin_id: "local.alpha",
          network: { host: "api.example.com", allowed: true },
        },
      },
      {
        method: "permission.set",
        params: {
          workspace_id: "w-00",
          plugin_id: "local.alpha",
          workspace: { access: "read", path: "notes", allowed: true },
        },
      },
      {
        method: "permission.set",
        params: { workspace_id: "w-00", plugin_id: "local.alpha", csp: { static: true } },
      },
      {
        method: "permission.set",
        params: { workspace_id: "w-00", plugin_id: "local.alpha", quota_mb: 512 },
      },
      { method: "permission.list_dirs", params: { workspace_id: "w-00", path: "notes" } },
      { method: "permission.list_dirs", params: { workspace_id: "w-00" } },
    ]);
  });
});
