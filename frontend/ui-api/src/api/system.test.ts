// 日志、缓存、设置、系统接入、挂载源与界面域单元测试：校验方法名与参数映射。

import { describe, expect, test } from "bun:test";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import { createHostApi } from "@cogx/ui-api/host";
import { createFakeTransport } from "@cogx/ui-api/test-support";

describe("log / cache / settings / system / source / ui 域", () => {
  // 覆盖：日志分页导出清理、缓存、设置（含代理合并）、自启、挂载源与界面语言。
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
      batch_startup_enabled: false,
      language: "zh-cn",
      exit_mode: "keep_in_tray",
      network_proxy: null,
      ui: "built-in.origin",
      theme: "",
      theme_schedule: { enabled: false, rules: [] },
    };
    const cacheList = { cache_root: "/tmp/cache", sessions: [] };
    const mountSource = {
      source_id: "mount-0123456789abcdef0123456789abcdef",
      path: "/tmp/dev",
      available: true,
      plugins: [],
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
      if (method === "log.cleanup") {
        return { deleted_files: 1, freed_bytes: 10 };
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
        return { sources: [mountSource] };
      }
      if (method === "source.mount.register" || method === "source.mount.rescan") {
        return { source: mountSource };
      }
      if (method === "source.mount.remove") {
        return { removed: true };
      }
      if (method === "ui.language.get") {
        return { language: null };
      }
      if (method === "ui.language.set") {
        return { language: "en" };
      }
      return { ok: true };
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
    expect(await api.log.cleanup({ log_type: "usage", before_date: "2026-12-01" })).toEqual({
      deleted_files: 1,
      freed_bytes: 10,
    });
    expect(await api.cache.list()).toEqual(cacheList);
    expect(await api.cache.clean(["sid1"], false)).toEqual({ removed_sessions: 1, freed_bytes: 8 });
    expect(await api.cache.clean([], true)).toEqual({ removed_sessions: 1, freed_bytes: 8 });
    expect(await api.settings.get()).toEqual(settings);
    expect(
      await api.settings.set({ startup_mode: "open_control_center", batch_startup_enabled: false }),
    ).toEqual(settings);
    expect(await api.settings.set({ network_proxy: "http://127.0.0.1:7890" })).toEqual(settings);
    expect(await api.settings.set({ network_proxy: null })).toEqual(settings);
    expect(await api.system.autostart.get()).toBe(true);
    expect(await api.system.autostart.set(true)).toBe(true);
    expect(await api.source.mount.list()).toEqual([mountSource]);
    expect(await api.source.mount.register("/tmp/dev")).toEqual(mountSource);
    expect(await api.source.mount.rescan(mountSource.source_id)).toEqual(mountSource);
    expect(await api.source.mount.remove(mountSource.source_id)).toBe(true);
    expect(await api.ui.language.get()).toBeNull();
    expect(await api.ui.language.set("en")).toBe("en");
    await api.ui.labels.set({
      control_window_title: "CogX",
      notify_window_title: "Notify",
      confirm_window_title: "Confirm",
      fault_window_title: "Fault",
      auth_window_title: "Auth",
      dock_window_title: "Dock",
      tray_show_control: "Show",
      tray_workspace_menu: "Workspaces",
      tray_workspace_empty: "None",
      tray_workspace_open: "{name} (open)",
      tray_solo_menu: "Widgets",
      tray_show_all: "Show all",
      tray_hide_all: "Hide all",
      tray_clear_click_through: "Clear",
      tray_solo_empty: "None",
      tray_solo_hide: "Hide: {title}",
      tray_solo_show: "Show: {title}",
      tray_solo_top: "Top: {title}",
      tray_solo_untop: "Untop: {title}",
      tray_solo_click_enable: "Click: {title}",
      tray_solo_click_disable: "Unclick: {title}",
      tray_solo_close: "Close: {title}",
      tray_quit: "Quit",
    });
    await api.ui.devtools.open("control");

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
      { method: "log.cleanup", params: { log_type: "usage", before_date: "2026-12-01" } },
      { method: "cache.list", params: {} },
      { method: "cache.clean", params: { staging_ids: ["sid1"], clear_all: false } },
      { method: "cache.clean", params: { staging_ids: [], clear_all: true } },
      { method: "settings.get", params: {} },
      {
        method: "settings.set",
        params: { startup_mode: "open_control_center", batch_startup_enabled: false },
      },
      { method: "settings.set", params: { network_proxy: "http://127.0.0.1:7890" } },
      { method: "settings.set", params: { network_proxy: null } },
      { method: "system.autostart.get", params: {} },
      { method: "system.autostart.set", params: { enabled: true } },
      { method: "source.mount.list", params: {} },
      { method: "source.mount.register", params: { path: "/tmp/dev" } },
      { method: "source.mount.rescan", params: { source_id: mountSource.source_id } },
      { method: "source.mount.remove", params: { source_id: mountSource.source_id } },
      { method: "ui.language.get", params: {} },
      { method: "ui.language.set", params: { language: "en" } },
      {
        method: "ui.labels.set",
        params: {
          control_window_title: "CogX",
          notify_window_title: "Notify",
          confirm_window_title: "Confirm",
          fault_window_title: "Fault",
          auth_window_title: "Auth",
          dock_window_title: "Dock",
          tray_show_control: "Show",
          tray_workspace_menu: "Workspaces",
          tray_workspace_empty: "None",
          tray_workspace_open: "{name} (open)",
          tray_solo_menu: "Widgets",
          tray_show_all: "Show all",
          tray_hide_all: "Hide all",
          tray_clear_click_through: "Clear",
          tray_solo_empty: "None",
          tray_solo_hide: "Hide: {title}",
          tray_solo_show: "Show: {title}",
          tray_solo_top: "Top: {title}",
          tray_solo_untop: "Untop: {title}",
          tray_solo_click_enable: "Click: {title}",
          tray_solo_click_disable: "Unclick: {title}",
          tray_solo_close: "Close: {title}",
          tray_quit: "Quit",
        },
      },
      { method: "ui.devtools.open", params: { window_label: "control" } },
    ]);
  });
});
