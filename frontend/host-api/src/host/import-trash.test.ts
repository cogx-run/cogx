// 宿主 API 客户端单元测试：校验参数映射与返回值解包。

import { describe, expect, test } from "bun:test";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import { createHostApi } from "@host-api/host";
import { createFakeTransport } from "@host-api/host/test-support";

describe("createHostApi", () => {
  // 覆盖：导入与回收站方法的方法名、snake_case 入参与结果解包。
  test("导入与回收站方法参数与返回值", async () => {
    const candidate: ImportCandidateView = {
      original_name: "我的工具",
      plugin_name: "wo-de-gong-ju",
    };
    const outcome: ImportOutcomeView = {
      staging_id: "sid",
      source_name: "bundle.zip",
      ok: true,
      error_code: null,
      error_message: null,
      plugins: [
        {
          original_name: "我的工具",
          plugin_id: "local.wo-de-gong-ju",
          source: "local",
          plugin_name: "wo-de-gong-ju",
        },
      ],
    };
    const trashEntry: TrashEntryView = {
      trash_name: "1-1_a.txt",
      original_path: "a.txt",
      deleted_at: 100,
      is_directory: false,
      size_bytes: 1,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.import.prepare") {
        return { staging_id: "sid", source_name: "bundle.zip", candidates: [candidate] };
      }
      if (method === "plugin.import.commit") {
        return { outcomes: [outcome] };
      }
      if (method === "plugin.import.clipboard") {
        return { outcome };
      }
      if (method === "trash.list") {
        return { entries: [trashEntry], size_bytes: 1, warn_bytes: 104857600 };
      }
      if (method === "trash.soft_delete" || method === "trash.restore") {
        return { entry: trashEntry };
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
    expect(await api.pluginImportPrepare("sid")).toEqual({
      staging_id: "sid",
      source_name: "bundle.zip",
      candidates: [candidate],
    });
    expect(await api.pluginImportCommit("w-00", ["sid"])).toEqual([outcome]);
    expect(await api.pluginImportClipboard("w-00", "<html></html>")).toEqual(outcome);
    expect(await api.pluginImportClipboard("w-00", "<html></html>", "Name")).toEqual(outcome);
    expect(await api.trashList("w-00")).toEqual({
      entries: [trashEntry],
      size_bytes: 1,
      warn_bytes: 104857600,
    });
    expect(await api.trashSoftDelete("w-00", "a.txt")).toEqual(trashEntry);
    expect(await api.trashRestore("w-00", "1-1_a.txt")).toEqual(trashEntry);
    expect(await api.trashPurge("w-00", "1-1_a.txt")).toBe(true);
    expect(await api.trashEmpty("w-00")).toBe(2);

    expect(calls[0]).toEqual({
      method: "plugin.import.prepare",
      params: { staging_id: "sid" },
    });
    expect(calls[1]).toEqual({
      method: "plugin.import.commit",
      params: { workspace_id: "w-00", staging_ids: ["sid"] },
    });
    expect(calls[2]).toEqual({
      method: "plugin.import.clipboard",
      params: { workspace_id: "w-00", html: "<html></html>" },
    });
    expect(calls[3]).toEqual({
      method: "plugin.import.clipboard",
      params: { workspace_id: "w-00", html: "<html></html>", name: "Name" },
    });
    expect(calls[4]).toEqual({ method: "trash.list", params: { workspace_id: "w-00" } });
    expect(calls[5]).toEqual({
      method: "trash.soft_delete",
      params: { workspace_id: "w-00", path: "a.txt" },
    });
    expect(calls[6]).toEqual({
      method: "trash.restore",
      params: { workspace_id: "w-00", trash_name: "1-1_a.txt" },
    });
    expect(calls[7]).toEqual({
      method: "trash.purge",
      params: { workspace_id: "w-00", trash_name: "1-1_a.txt" },
    });
    expect(calls[8]).toEqual({ method: "trash.empty", params: { workspace_id: "w-00" } });
  });
});
