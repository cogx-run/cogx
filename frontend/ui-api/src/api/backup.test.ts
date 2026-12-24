// 备份域单元测试：校验备份列表、回退与清理的参数映射和返回值解包。

import { describe, expect, test } from "bun:test";
import type { BackupView } from "@cogx/shared/types/BackupView";
import { createHostApi } from "@cogx/ui-api/host";
import { createFakeTransport } from "@cogx/ui-api/test-support";

describe("backup 域", () => {
  // 覆盖：备份列表、回退与清理的参数映射和返回值。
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
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "backup.list") {
        return { backups: [backup] };
      }
      if (method === "backup.restore") {
        return { restored: true };
      }
      return { deleted_backups: 2, freed_bytes: 64 };
    });
    const api = createHostApi(transport);

    expect(await api.backup.list()).toEqual([backup]);
    expect(
      await api.backup.list({ workspaceId: "w-00", kind: "plugin", targetId: "local.demo" }),
    ).toEqual([backup]);
    expect(
      await api.backup.restore(
        { kind: "plugin", workspaceId: "w-00", targetId: "local.demo" },
        "1000_1.0.0",
      ),
    ).toBe(true);
    expect(
      await api.backup.cleanup(
        { kind: "plugin", workspaceId: "w-00", targetId: "local.demo" },
        {
          keep_count: 2,
        },
      ),
    ).toEqual({
      deleted_backups: 2,
      freed_bytes: 64,
    });
    expect(
      await api.backup.cleanup({ kind: "theme", targetId: "local.dark" }, { older_than_days: 30 }),
    ).toEqual({
      deleted_backups: 2,
      freed_bytes: 64,
    });

    expect(calls[0]).toEqual({ method: "backup.list", params: {} });
    expect(calls[1]).toEqual({
      method: "backup.list",
      params: { workspace_id: "w-00", kind: "plugin", target_id: "local.demo" },
    });
    expect(calls[2]).toEqual({
      method: "backup.restore",
      params: {
        kind: "plugin",
        target_id: "local.demo",
        workspace_id: "w-00",
        name: "1000_1.0.0",
      },
    });
    expect(calls[3]).toEqual({
      method: "backup.cleanup",
      params: {
        kind: "plugin",
        target_id: "local.demo",
        workspace_id: "w-00",
        keep_count: 2,
      },
    });
    expect(calls[4]).toEqual({
      method: "backup.cleanup",
      params: { kind: "theme", target_id: "local.dark", older_than_days: 30 },
    });
  });
});
