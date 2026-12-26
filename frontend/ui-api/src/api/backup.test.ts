// 备份域单元测试：校验备份列表、回退与清理的参数和原始响应。

import { describe, expect, test } from "bun:test";
import type { BackupView } from "@cogx/shared/types/BackupView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("backup 域", () => {
  // 覆盖：备份列表、回退与清理的 snake_case 对象参数与原始响应。
  test("备份方法参数与返回值", async () => {
    const backup: BackupView = {
      kind: "plugin",
      workspace_id: "w-00",
      target_id: "local.demo",
      name: "1000_1.0.0",
      timestamp_ms: 1000,
      version: "1.0.0",
      size_bytes: 128,
      in_use: false,
    };
    const listResult = {
      backups: [backup],
      page: 1,
      page_size: 50,
      total: 1,
      has_more: false,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "backup.list") {
        return listResult;
      }
      if (method === "backup.restore") {
        return { restored: true };
      }
      return { deleted_backups: 2, freed_bytes: 64 };
    });
    const api = createHostApi(transport);
    expect(await api.backup.list()).toEqual(listResult);
    expect(
      await api.backup.list({
        workspace_id: "w-00",
        kind: "plugin",
        target_id: "local.demo",
        page: 1,
        page_size: 50,
      }),
    ).toEqual(listResult);
    expect(
      await api.backup.restore({
        kind: "plugin",
        workspace_id: "w-00",
        target_id: "local.demo",
        name: "1000_1.0.0",
      }),
    ).toEqual({ restored: true });
    expect(
      await api.backup.cleanup({
        kind: "plugin",
        workspace_id: "w-00",
        target_id: "local.demo",
        keep_count: 2,
      }),
    ).toEqual({ deleted_backups: 2, freed_bytes: 64 });
    expect(
      await api.backup.cleanup({ kind: "theme", target_id: "local.dark", older_than_days: 30 }),
    ).toEqual({ deleted_backups: 2, freed_bytes: 64 });
    expect(calls).toEqual([
      { method: "backup.list", params: {} },
      {
        method: "backup.list",
        params: {
          workspace_id: "w-00",
          kind: "plugin",
          target_id: "local.demo",
          page: 1,
          page_size: 50,
        },
      },
      {
        method: "backup.restore",
        params: {
          kind: "plugin",
          workspace_id: "w-00",
          target_id: "local.demo",
          name: "1000_1.0.0",
        },
      },
      {
        method: "backup.cleanup",
        params: { kind: "plugin", workspace_id: "w-00", target_id: "local.demo", keep_count: 2 },
      },
      {
        method: "backup.cleanup",
        params: { kind: "theme", target_id: "local.dark", older_than_days: 30 },
      },
    ]);
  });
});
