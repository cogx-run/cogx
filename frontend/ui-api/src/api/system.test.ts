// 日志、缓存、设置、自启与挂载源域单元测试：校验对象参数与原始响应。

import { describe, expect, test } from "bun:test";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("log / cache / settings / system / source 域", () => {
  // 覆盖：日志分页导出清理、缓存、设置（含代理合并）、自启与挂载源。
  test("系统类域方法参数与返回值", async () => {
    const logResult = {
      entries: [],
      page: 2,
      page_size: 50,
      total: 0,
      has_more: false,
    };
    const settings: GlobalSettings = {
      startup_mode: "open_control_center",
      language: "zh-cn",
      exit_mode: "keep_in_tray",
      network_proxy: null,
      ui: "built-in.origin",
      theme: "",
      theme_schedule: { enabled: false, rules: [] },
      developer_mode: false,
      control_sidebar_width: 220,
      workspace_sidebar_width: 240,
    };
    const cacheList = {
      cache_root: "/tmp/cache",
      sessions: [],
      total_bytes: 0,
      page: 1,
      page_size: 50,
      total: 0,
      has_more: false,
    };
    const mountSource = {
      source_id: "mount-0123456789abcdef0123456789abcdef",
      title: "dev",
      path: "/tmp/dev",
      available: true,
      plugins: [],
      themes: [],
      uis: [],
      created_at: 1,
      updated_at: 2,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "log.list") {
        return logResult;
      }
      if (method === "log.export") {
        return { path: "/logs/exports/e.jsonl", count: 2, bytes: 20 };
      }
      if (method === "log.filters") {
        return {
          log_types: ["system"],
          levels: ["info"],
          workspace_ids: ["w-00"],
          sources: ["local"],
          partitions: ["core"],
        };
      }
      if (method === "log.cleanup") {
        return { deleted_entries: 3, deleted_files: 1, freed_bytes: 10 };
      }
      if (method === "log.open_dir" || method === "log.open_export_dir") {
        return { ok: true };
      }
      if (method === "source.mount.open_dir") {
        return { ok: true };
      }
      if (method === "cache.list") {
        return cacheList;
      }
      if (method === "cache.clean") {
        return { removed_sessions: 1, freed_bytes: 8 };
      }
      if (method === "settings.get" || method === "settings.set") {
        return { settings };
      }
      if (method === "system.autostart.get" || method === "system.autostart.set") {
        return { enabled: true };
      }
      if (method === "source.mount.list") {
        return {
          sources: [mountSource],
          page: 1,
          page_size: 30,
          total: 1,
          has_more: false,
        };
      }
      if (
        method === "source.mount.register" ||
        method === "source.mount.rescan" ||
        method === "source.mount.rename"
      ) {
        return { source: mountSource };
      }
      if (method === "source.mount.remove") {
        return { removed: true };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(
      await api.log.list({
        log_type: "system",
        levels: ["error"],
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        page: 2,
        page_size: 50,
      }),
    ).toEqual(logResult);
    expect(await api.log.export({ log_type: "startup", levels: ["warn"] })).toEqual({
      path: "/logs/exports/e.jsonl",
      count: 2,
      bytes: 20,
    });
    expect(
      await api.log.cleanup({
        log_type: "usage",
        levels: ["warn"],
        workspace_id: "w-00",
        partition: "core",
      }),
    ).toEqual({
      deleted_entries: 3,
      deleted_files: 1,
      freed_bytes: 10,
    });
    expect(await api.log.filters()).toEqual({
      log_types: ["system"],
      levels: ["info"],
      workspace_ids: ["w-00"],
      sources: ["local"],
      partitions: ["core"],
    });
    expect(await api.log.open_dir()).toEqual({ ok: true });
    expect(await api.log.open_export_dir()).toEqual({ ok: true });
    expect(await api.cache.list()).toEqual(cacheList);
    expect(await api.cache.list({ page: 2, page_size: 20 })).toEqual(cacheList);
    expect(await api.cache.clean({ staging_ids: ["sid1"], clear_all: false })).toEqual({
      removed_sessions: 1,
      freed_bytes: 8,
    });
    expect(await api.cache.clean({ clear_all: true })).toEqual({
      removed_sessions: 1,
      freed_bytes: 8,
    });
    expect(await api.settings.get()).toEqual({ settings });
    expect(await api.settings.set({ startup_mode: "open_control_center" })).toEqual({ settings });
    expect(await api.settings.set({ network_proxy: "http://127.0.0.1:7890" })).toEqual({
      settings,
    });
    expect(await api.settings.set({ network_proxy: null })).toEqual({ settings });
    expect(await api.system.autostart.get()).toEqual({ enabled: true });
    expect(await api.system.autostart.set({ enabled: true })).toEqual({ enabled: true });
    expect(await api.source.mount.list()).toEqual({
      sources: [mountSource],
      page: 1,
      page_size: 30,
      total: 1,
      has_more: false,
    });
    expect(await api.source.mount.register({ path: "/tmp/dev" })).toEqual({
      source: mountSource,
    });
    expect(await api.source.mount.rescan({ source_id: mountSource.source_id })).toEqual({
      source: mountSource,
    });
    expect(
      await api.source.mount.rename({ source_id: mountSource.source_id, title: "My Dev" }),
    ).toEqual({ source: mountSource });
    expect(await api.source.mount.open_dir({ source_id: mountSource.source_id })).toEqual({
      ok: true,
    });
    expect(await api.source.mount.remove({ source_id: mountSource.source_id })).toEqual({
      removed: true,
    });
    expect(calls).toEqual([
      {
        method: "log.list",
        params: {
          log_type: "system",
          levels: ["error"],
          workspace_id: "w-00",
          plugin_id: "local.alpha",
          page: 2,
          page_size: 50,
        },
      },
      { method: "log.export", params: { log_type: "startup", levels: ["warn"] } },
      {
        method: "log.cleanup",
        params: {
          log_type: "usage",
          levels: ["warn"],
          workspace_id: "w-00",
          partition: "core",
        },
      },
      { method: "log.filters", params: {} },
      { method: "log.open_dir", params: {} },
      { method: "log.open_export_dir", params: {} },
      { method: "cache.list", params: {} },
      { method: "cache.list", params: { page: 2, page_size: 20 } },
      { method: "cache.clean", params: { staging_ids: ["sid1"], clear_all: false } },
      { method: "cache.clean", params: { clear_all: true } },
      { method: "settings.get", params: {} },
      {
        method: "settings.set",
        params: { startup_mode: "open_control_center" },
      },
      { method: "settings.set", params: { network_proxy: "http://127.0.0.1:7890" } },
      { method: "settings.set", params: { network_proxy: null } },
      { method: "system.autostart.get", params: {} },
      { method: "system.autostart.set", params: { enabled: true } },
      { method: "source.mount.list", params: {} },
      { method: "source.mount.register", params: { path: "/tmp/dev" } },
      { method: "source.mount.rescan", params: { source_id: mountSource.source_id } },
      {
        method: "source.mount.rename",
        params: { source_id: mountSource.source_id, title: "My Dev" },
      },
      { method: "source.mount.open_dir", params: { source_id: mountSource.source_id } },
      { method: "source.mount.remove", params: { source_id: mountSource.source_id } },
    ]);
  });
});
