// 回收站域单元测试：校验方法名、对象参数与原始响应。

import { describe, expect, test } from "bun:test";
import type { TrashEntryView } from "@cogx/shared/types/TrashEntryView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("trash 域", () => {
  // 覆盖：列表、软删除、恢复、彻底删除与清空。
  test("回收站方法参数与返回值", async () => {
    const entry: TrashEntryView = {
      trash_name: "1-1_a.txt",
      original_path: "a.txt",
      deleted_at: 100,
      is_directory: false,
      size_bytes: 1,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "trash.list") {
        return { entries: [entry], warn_bytes: 104857600 };
      }
      if (method === "trash.soft_delete" || method === "trash.restore") {
        return { entry };
      }
      if (method === "trash.purge") {
        return { removed: true };
      }
      if (method === "trash.empty") {
        return { removed: 2 };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.trash.list({ workspace_id: "w-00" })).toEqual({
      entries: [entry],
      warn_bytes: 104857600,
    });
    expect(await api.trash.soft_delete({ workspace_id: "w-00", path: "a.txt" })).toEqual({
      entry,
    });
    expect(await api.trash.restore({ workspace_id: "w-00", trash_name: "1-1_a.txt" })).toEqual({
      entry,
    });
    expect(await api.trash.purge({ workspace_id: "w-00", trash_name: "1-1_a.txt" })).toEqual({
      removed: true,
    });
    expect(await api.trash.empty({ workspace_id: "w-00" })).toEqual({ removed: 2 });
    expect(calls).toEqual([
      { method: "trash.list", params: { workspace_id: "w-00" } },
      { method: "trash.soft_delete", params: { workspace_id: "w-00", path: "a.txt" } },
      { method: "trash.restore", params: { workspace_id: "w-00", trash_name: "1-1_a.txt" } },
      { method: "trash.purge", params: { workspace_id: "w-00", trash_name: "1-1_a.txt" } },
      { method: "trash.empty", params: { workspace_id: "w-00" } },
    ]);
  });
});
