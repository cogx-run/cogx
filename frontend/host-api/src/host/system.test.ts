// 宿主 API 客户端单元测试：校验参数映射与返回值解包。

import { describe, expect, test } from "bun:test";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { PushFrame } from "@shared/types/PushFrame";
import { createHostApi } from "@host-api/host";
import { createFakeTransport } from "@host-api/host/test-support";

describe("createHostApi", () => {
  // 覆盖：推送帧映射为事件名与数据回调。
  test("推送事件映射", () => {
    const { transport, emitPush } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    const received: Array<{ event: string; workspace: unknown }> = [];
    api.onPush((event, data) => {
      const record = typeof data === "object" && data !== null && !Array.isArray(data) ? data : {};
      received.push({ event, workspace: record["workspace_id"] });
    });
    emitPush({
      event: "plugins-changed",
      sender: "CogX",
      data: { workspace_id: "w-00" },
    } as unknown as PushFrame);
    expect(received).toEqual([{ event: "plugins-changed", workspace: "w-00" }]);
  });
  // 覆盖：语言查询/设置、原生文案下发与多推送处理器共存。
  test("语言与原生文案方法参数及多推送处理器", async () => {
    const { transport, calls, emitPush } = createFakeTransport((method) => {
      if (method === "language.get") {
        return { language: null };
      }
      if (method === "language.set") {
        return { language: "en" };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    expect(await api.languageGet()).toBeNull();
    expect(await api.languageSet("en")).toBe("en");
    await api.uiSetLabels({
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
    expect(calls[0]).toEqual({ method: "language.get", params: {} });
    expect(calls[1]).toEqual({ method: "language.set", params: { language: "en" } });
    expect(calls[2].method).toBe("ui.set_labels");
    expect(calls[2].params).toMatchObject({ tray_quit: "Quit" });
    const first: string[] = [];
    const second: string[] = [];
    api.onPush((event) => {
      first.push(event);
    });
    api.onPush((event) => {
      second.push(event);
    });
    emitPush({
      event: "language-changed",
      sender: "CogX",
      data: { language: "en" },
    } as unknown as PushFrame);
    expect(first).toEqual(["language-changed"]);
    expect(second).toEqual(["language-changed"]);
  });
  // 覆盖：数据管理、日志、缓存、启动偏好与通知确认回调的方法名与 snake_case 参数。
  test("控制中心方法参数与返回值", async () => {
    const report = {
      workspace_id: "w-00",
      plugins: [],
      total_code_bytes: 0,
      total_data_bytes: 0,
      cogx_memory_bytes: null,
      collected_at: 1,
    };
    const residual = {
      workspace_id: "w-00",
      entries: [],
      total_bytes: 0,
      collected_at: 1,
    };
    const logResult = { entries: [], has_more: false };
    const settings: GlobalSettings = {
      startup_mode: "open_control_center",
      batch_startup_enabled: false,
      language: "zh-cn",
      exit_mode: "keep_in_tray",
      network_proxy: null,
    };
    const cacheReport = { cache_root: "/tmp/cache", total_bytes: 0, sessions: [] };
    const mountSource = {
      source_id: "mount-0123456789abcdef0123456789abcdef",
      path: "/tmp/dev",
      available: true,
      plugins: [],
      created_at: 1,
      updated_at: 2,
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.update") {
        return { workspace: { workspace_id: "w-00", open_on_startup: true } };
      }
      if (method === "workspace.data_report") {
        return { report };
      }
      if (method === "workspace.residual_list") {
        return { report: residual };
      }
      if (method === "workspace.cleanup") {
        return { freed_bytes: 12, plugin_count: 0 };
      }
      if (method === "log.query") {
        return logResult;
      }
      if (method === "log.export") {
        return { path: "/logs/exports/e.jsonl", count: 2, bytes: 20 };
      }
      if (method === "log.cleanup") {
        return { deleted_files: 1, freed_bytes: 10 };
      }
      if (method === "cache.list") {
        return { report: cacheReport };
      }
      if (method === "cache.clean") {
        return { removed_sessions: 1, freed_bytes: 8 };
      }
      if (method === "settings.get" || method === "settings.set") {
        return { settings };
      }
      if (method === "system.proxy.get" || method === "system.proxy.set") {
        return { proxy: "http://127.0.0.1:7890" };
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
      if (method === "confirm.respond") {
        return { resolved: true };
      }
      if (method === "fault.resolve") {
        return { resolved: true };
      }
      if (method === "dialog.pick_directory") {
        return { path: "/tmp/selected" };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    expect(await api.workspaceUpdate("w-00", { open_on_startup: true })).toMatchObject({
      open_on_startup: true,
    });
    expect(await api.workspaceDataReport("w-00")).toEqual(report);
    expect(await api.workspaceResidualList("w-00")).toEqual(residual);
    expect(await api.workspaceCleanup("w-00", "config", "local.alpha")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
    });
    expect(await api.workspaceCleanup("w-00", "storage", "local.alpha")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
    });
    expect(await api.workspaceCleanup("w-00", "auth", "local.alpha")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
    });
    expect(await api.workspaceCleanup("w-00", "all")).toEqual({
      freed_bytes: 12,
      plugin_count: 0,
    });
    expect(
      await api.logQuery({
        log_type: "system",
        levels: ["error"],
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        offset: 20,
        limit: 50,
      }),
    ).toEqual(logResult);
    expect(await api.logExport({ log_type: "startup", levels: ["warn"] })).toEqual({
      path: "/logs/exports/e.jsonl",
      count: 2,
      bytes: 20,
    });
    expect(await api.logCleanup({ log_type: "usage", before_date: "2026-12-01" })).toEqual({
      deleted_files: 1,
      freed_bytes: 10,
    });
    expect(await api.cacheList()).toEqual(cacheReport);
    expect(await api.cacheClean(["sid1"], false)).toEqual({ removed_sessions: 1, freed_bytes: 8 });
    expect(await api.cacheClean([], true)).toEqual({ removed_sessions: 1, freed_bytes: 8 });
    expect(await api.settingsGet()).toEqual(settings);
    expect(
      await api.settingsSet({ startup_mode: "open_control_center", batch_startup_enabled: false }),
    ).toEqual(settings);
    expect(await api.systemProxyGet()).toBe("http://127.0.0.1:7890");
    expect(await api.systemProxySet("http://127.0.0.1:7890")).toBe("http://127.0.0.1:7890");
    expect(await api.systemAutostartGet()).toBe(true);
    expect(await api.systemAutostartSet(true)).toBe(true);
    expect(await api.sourceMountList()).toEqual([mountSource]);
    expect(await api.sourceMountRegister("/tmp/dev")).toEqual(mountSource);
    expect(await api.sourceMountRescan(mountSource.source_id)).toEqual(mountSource);
    expect(await api.sourceMountRemove(mountSource.source_id)).toBe(true);
    await api.notifyAck("n-1", "click");
    await api.notifyAck("n-2", "dismiss");
    expect(await api.confirmRespond("n-3", true)).toBe(true);
    expect(await api.faultResolve("n-5", "restart")).toBe(true);
    await api.uiOpenDevtools("control");
    expect(await api.dialogPickDirectory("选择目录")).toBe("/tmp/selected");

    expect(calls).toEqual([
      {
        method: "workspace.update",
        params: { workspace_id: "w-00", open_on_startup: true },
      },
      { method: "workspace.data_report", params: { workspace_id: "w-00" } },
      { method: "workspace.residual_list", params: { workspace_id: "w-00" } },
      {
        method: "workspace.cleanup",
        params: { workspace_id: "w-00", target: "config", plugin_id: "local.alpha" },
      },
      {
        method: "workspace.cleanup",
        params: { workspace_id: "w-00", target: "storage", plugin_id: "local.alpha" },
      },
      {
        method: "workspace.cleanup",
        params: { workspace_id: "w-00", target: "auth", plugin_id: "local.alpha" },
      },
      {
        method: "workspace.cleanup",
        params: { workspace_id: "w-00", target: "all" },
      },
      {
        method: "log.query",
        params: {
          log_type: "system",
          levels: ["error"],
          workspace_id: "w-00",
          plugin_id: "local.alpha",
          offset: 20,
          limit: 50,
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
      { method: "system.proxy.get", params: {} },
      { method: "system.proxy.set", params: { proxy: "http://127.0.0.1:7890" } },
      { method: "system.autostart.get", params: {} },
      { method: "system.autostart.set", params: { enabled: true } },
      { method: "source.mount.list", params: {} },
      { method: "source.mount.register", params: { path: "/tmp/dev" } },
      {
        method: "source.mount.rescan",
        params: { source_id: mountSource.source_id },
      },
      {
        method: "source.mount.remove",
        params: { source_id: mountSource.source_id },
      },
      { method: "notify.ack", params: { notification_id: "n-1", action: "click" } },
      { method: "notify.ack", params: { notification_id: "n-2", action: "dismiss" } },
      { method: "confirm.respond", params: { request_id: "n-3", confirmed: true } },
      { method: "fault.resolve", params: { fault_id: "n-5", action: "restart" } },
      { method: "ui.open_devtools", params: { window_label: "control" } },
      { method: "dialog.pick_directory", params: { title: "选择目录" } },
    ]);
  });
});
