// 宿主 API 客户端单元测试：校验方法名、snake_case 入参与结果解包。

import { describe, expect, test } from "bun:test";
import type { AuthRecord } from "@shared/types/AuthRecord";
import type { DockConfig } from "@shared/types/DockConfig";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { NetworkPermission } from "@shared/types/NetworkPermission";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetInput } from "@shared/types/PresetInput";
import type { PresetView } from "@shared/types/PresetView";
import type { PushFrame } from "@shared/types/PushFrame";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { createHostApi } from "@src/api/host";
import type { HostTransport } from "@src/api/transport";

interface RecordedCall {
  method: string;
  params: JsonValue;
}

// 构造记录请求参数的假传输层。
function createFakeTransport(responder: (method: string, params: JsonValue) => unknown): {
  transport: HostTransport;
  calls: RecordedCall[];
  emitPush: (frame: PushFrame) => void;
} {
  const calls: RecordedCall[] = [];
  let pushHandler: ((frame: PushFrame) => void) | null = null;
  const transport: HostTransport = {
    start() {},
    dispose() {},
    async request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
      calls.push({ method, params });
      return responder(method, params) as T;
    },
    addOnOpen() {},
    setPushHandler(handler) {
      pushHandler = handler;
    },
  };
  return {
    transport,
    calls,
    emitPush: (frame) => {
      if (pushHandler !== null) {
        pushHandler(frame);
      }
    },
  };
}

// 宿主 API 方法封装：参数与返回值映射。
describe("createHostApi", () => {
  // 覆盖：工作区列表、登记、打开与关闭的参数和返回解包。
  test("工作区方法参数与返回值", async () => {
    const workspace: WorkspaceView = {
      workspace_id: "w-00",
      name: "demo",
      path: "/tmp/demo",
      last_opened_at: null,
      open_on_startup: false,
      open: false,
      theme_color: "#0ea5e9",
      missing: false,
      plugin_count: 0,
      plugin_titles: [],
      clear_auth_on_update: true,
      external_editor: "vscode",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "workspace.list") {
        return { workspaces: [workspace] };
      }
      return { workspace: { ...workspace, open: method === "workspace.open" } };
    });
    const api = createHostApi(transport);
    expect(await api.listWorkspaces()).toEqual([workspace]);
    expect(await api.registerWorkspace("/tmp/demo", "demo", true)).toMatchObject({ name: "demo" });
    expect(await api.registerWorkspace("/tmp/demo")).toMatchObject({ name: "demo" });
    expect(await api.openWorkspace("w-00")).toMatchObject({ open: true });
    expect(await api.closeWorkspace("w-00")).toMatchObject({ open: false });
    expect(calls[0]).toEqual({ method: "workspace.list", params: {} });
    expect(calls[1]).toEqual({
      method: "workspace.register",
      params: { path: "/tmp/demo", name: "demo", open_on_startup: true },
    });
    expect(calls[2]).toEqual({
      method: "workspace.register",
      params: { path: "/tmp/demo", open_on_startup: false },
    });
    expect(calls[3]).toEqual({ method: "workspace.open", params: { workspace_id: "w-00" } });
    expect(calls[4]).toEqual({ method: "workspace.close", params: { workspace_id: "w-00" } });
    expect(
      await api.updateWorkspacePreferences("w-00", {
        clear_auth_on_update: false,
        external_editor: "cursor",
      }),
    ).toMatchObject({ workspace_id: "w-00" });
    expect(calls[5]).toEqual({
      method: "workspace.update_preferences",
      params: {
        workspace_id: "w-00",
        clear_auth_on_update: false,
        external_editor: "cursor",
      },
    });
    await api.openWorkspaceEditor("w-00");
    expect(calls[6]).toEqual({
      method: "workspace.open_editor",
      params: { workspace_id: "w-00" },
    });
  });

  // 覆盖：插件列表、收藏、启用、打开与关闭的参数和返回值。
  test("插件方法参数与返回值", async () => {
    const plugin: PluginView = {
      plugin_id: "local.demo",
      source: "local",
      plugin_name: "demo",
      title: "Demo",
      description: "",
      version: "1.0.0",
      icon: null,
      icon_data_url: null,
      default_mode: "dock",
      is_weblet: false,
      navbar: false,
      configurable: false,
      open_with_workspace: false,
      authorized_network: false,
      authorized_workspace: false,
      code_bytes: 0,
      data_bytes: 0,
      installed: true,
      favorited: true,
      enabled: true,
      auto_reload: false,
      running: false,
      running_mode: null,
      running_preset_id: null,
      state: null,
      domain: "demo.local.w-00.localhost",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.list") {
        return { plugins: [plugin] };
      }
      return { plugin };
    });
    const api = createHostApi(transport);
    expect(await api.listPlugins("w-00")).toEqual([plugin]);
    expect(await api.setPluginFavorite("w-00", "local.demo", true)).toEqual(plugin);
    expect(await api.setPluginEnabled("w-00", "local.demo", false)).toEqual(plugin);
    expect(await api.setPluginAutoReload("w-00", "local.demo", true)).toEqual(plugin);
    expect(await api.setPluginNavbar("w-00", "local.demo", true)).toEqual(plugin);
    expect(await api.openPlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.closePlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.clonePlugin("w-00", "local.demo")).toEqual(plugin);
    expect(await api.clonePlugin("w-00", "local.demo", true)).toEqual(plugin);
    expect(calls[0]).toEqual({ method: "plugin.list", params: { workspace_id: "w-00" } });
    expect(calls[1]).toEqual({
      method: "plugin.set_favorite",
      params: { workspace_id: "w-00", plugin_id: "local.demo", favorited: true },
    });
    expect(calls[2]).toEqual({
      method: "plugin.set_enabled",
      params: { workspace_id: "w-00", plugin_id: "local.demo", enabled: false },
    });
    expect(calls[3]).toEqual({
      method: "plugin.set_auto_reload",
      params: { workspace_id: "w-00", plugin_id: "local.demo", auto_reload: true },
    });
    expect(calls[4]).toEqual({
      method: "plugin.set_navbar",
      params: { workspace_id: "w-00", plugin_id: "local.demo", navbar: true },
    });
    expect(calls[5]).toEqual({
      method: "plugin.open",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[6]).toEqual({
      method: "plugin.close",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[7]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: false },
    });
    expect(calls[8]).toEqual({
      method: "plugin.clone",
      params: { workspace_id: "w-00", plugin_id: "local.demo", copy_data: true },
    });
  });

  // 覆盖：运行中插件列表、外观局部更新、形态切换、居中与调试开关的参数与解包。
  test("运行中插件窗口方法参数与返回值", async () => {
    const running: RunningPluginView = {
      plugin_id: "local.demo",
      title: "Demo",
      mode: "solo",
      is_weblet: false,
      state: "ready",
      started_at: 1000,
      preset_id: null,
      solo_window: {
        x: 0,
        y: 0,
        width: 360,
        height: 480,
        always_on_top: false,
        click_through: false,
        frame: false,
        opacity: 1,
        background_color: null,
      },
      devtools_open: false,
      memory_bytes: null,
    };
    const plugin: PluginView = {
      plugin_id: "local.demo",
      source: "local",
      plugin_name: "demo",
      title: "Demo",
      description: "",
      version: "1.0.0",
      icon: null,
      icon_data_url: null,
      default_mode: "dock",
      is_weblet: false,
      navbar: false,
      configurable: false,
      open_with_workspace: false,
      authorized_network: false,
      authorized_workspace: false,
      code_bytes: 0,
      data_bytes: 0,
      installed: true,
      favorited: true,
      enabled: true,
      auto_reload: false,
      running: true,
      running_mode: "dock",
      running_preset_id: null,
      state: "loading",
      domain: "demo.local.w-00.localhost",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "plugin.running_list") {
        return { plugins: [running] };
      }
      if (method === "plugin.switch_mode") {
        return { plugin };
      }
      return { plugin: running };
    });
    const api = createHostApi(transport);
    expect(await api.listRunningPlugins("w-00")).toEqual([running]);
    expect(
      await api.setWindowAppearance("w-00", "local.demo", {
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.5,
        background_color: "#112233",
      }),
    ).toEqual(running);
    expect(await api.setWindowAppearance("w-00", "local.demo", { background_color: null })).toEqual(
      running,
    );
    expect(await api.switchPluginMode("w-00", "local.demo", "dock")).toEqual(plugin);
    expect(await api.centerPluginWindow("w-00", "local.demo")).toEqual(running);
    expect(await api.setWindowDevtools("w-00", "local.demo", true)).toEqual(running);
    expect(calls[0]).toEqual({
      method: "plugin.running_list",
      params: { workspace_id: "w-00" },
    });
    expect(calls[1]).toEqual({
      method: "plugin.set_window_appearance",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.demo",
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.5,
        background_color: "#112233",
      },
    });
    expect(calls[2]).toEqual({
      method: "plugin.set_window_appearance",
      params: { workspace_id: "w-00", plugin_id: "local.demo", background_color: null },
    });
    expect(calls[3]).toEqual({
      method: "plugin.switch_mode",
      params: { workspace_id: "w-00", plugin_id: "local.demo", mode: "dock" },
    });
    expect(calls[4]).toEqual({
      method: "plugin.center_window",
      params: { workspace_id: "w-00", plugin_id: "local.demo" },
    });
    expect(calls[5]).toEqual({
      method: "plugin.set_window_devtools",
      params: { workspace_id: "w-00", plugin_id: "local.demo", open: true },
    });
  });

  // 覆盖：分屏预设与程序坞方法的入参与结果解包。
  test("分屏预设与程序坞方法参数与返回值", async () => {
    const preset: PresetView = {
      preset_id: "p-00",
      name: "办公",
      mode: "dock",
      layout: "two",
      panel_slots: ["local.demo", null],
      solo_slots: [],
      running: false,
      running_place: null,
    };
    const input: PresetInput = {
      preset_id: null,
      name: "办公",
      mode: "dock",
      layout: "two",
      panel_slots: ["local.demo", null],
      solo_slots: [],
    };
    const dock: DockConfig = {
      detached: false,
      edge: "left",
      items: [{ kind: "plugin", id: "local.demo" }],
      hidden: [],
    };
    const plugin: PluginView = {
      plugin_id: "local.demo",
      source: "local",
      plugin_name: "demo",
      title: "Demo",
      description: "",
      version: "1.0.0",
      icon: null,
      icon_data_url: null,
      default_mode: "dock",
      is_weblet: false,
      navbar: false,
      configurable: false,
      open_with_workspace: false,
      authorized_network: false,
      authorized_workspace: false,
      code_bytes: 0,
      data_bytes: 0,
      installed: true,
      favorited: true,
      enabled: true,
      auto_reload: false,
      running: false,
      running_mode: null,
      running_preset_id: null,
      state: null,
      domain: "demo.local.w-00.localhost",
    };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "preset.list") {
        return { presets: [preset] };
      }
      if (method === "preset.delete") {
        return { removed: true };
      }
      if (method === "preset.reopen_slot") {
        return { plugin };
      }
      if (method === "dock.get" || method === "dock.save") {
        return { dock };
      }
      return { preset };
    });
    const api = createHostApi(transport);
    expect(await api.listPresets("w-00")).toEqual([preset]);
    expect(await api.savePreset("w-00", input)).toEqual(preset);
    expect(await api.deletePreset("w-00", "p-00")).toBe(true);
    expect(await api.openPreset("w-00", "p-00")).toEqual(preset);
    expect(await api.reopenPresetSlot("w-00", "p-00", "local.demo")).toEqual(plugin);
    expect(await api.getDock("w-00")).toEqual(dock);
    expect(await api.saveDock("w-00", dock)).toEqual(dock);
    expect(calls[0]).toEqual({ method: "preset.list", params: { workspace_id: "w-00" } });
    expect(calls[1]).toEqual({
      method: "preset.save",
      params: { workspace_id: "w-00", preset: input },
    });
    expect(calls[2]).toEqual({
      method: "preset.delete",
      params: { workspace_id: "w-00", preset_id: "p-00" },
    });
    expect(calls[3]).toEqual({
      method: "preset.open",
      params: { workspace_id: "w-00", preset_id: "p-00" },
    });
    expect(calls[4]).toEqual({
      method: "preset.reopen_slot",
      params: { workspace_id: "w-00", preset_id: "p-00", plugin_id: "local.demo" },
    });
    expect(calls[5]).toEqual({ method: "dock.get", params: { workspace_id: "w-00" } });
    expect(calls[6]).toEqual({
      method: "dock.save",
      params: { workspace_id: "w-00", dock },
    });
  });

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
      if (method === "plugin.prepare_staging") {
        return { staging_id: "sid", source_name: "bundle.zip", candidates: [candidate] };
      }
      if (method === "plugin.import_staging") {
        return { outcomes: [outcome] };
      }
      if (method === "plugin.import_clipboard") {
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
    expect(await api.prepareStaging("sid")).toEqual({
      staging_id: "sid",
      source_name: "bundle.zip",
      candidates: [candidate],
    });
    expect(await api.importStaging("w-00", ["sid"])).toEqual([outcome]);
    expect(await api.importClipboard("w-00", "<html></html>")).toEqual(outcome);
    expect(await api.importClipboard("w-00", "<html></html>", "Name")).toEqual(outcome);
    expect(await api.listTrash("w-00")).toEqual({
      entries: [trashEntry],
      size_bytes: 1,
      warn_bytes: 104857600,
    });
    expect(await api.softDeleteToTrash("w-00", "a.txt")).toEqual(trashEntry);
    expect(await api.restoreTrash("w-00", "1-1_a.txt")).toEqual(trashEntry);
    expect(await api.purgeTrash("w-00", "1-1_a.txt")).toBe(true);
    expect(await api.emptyTrash("w-00")).toBe(2);

    expect(calls[0]).toEqual({
      method: "plugin.prepare_staging",
      params: { staging_id: "sid" },
    });
    expect(calls[1]).toEqual({
      method: "plugin.import_staging",
      params: { workspace_id: "w-00", staging_ids: ["sid"] },
    });
    expect(calls[2]).toEqual({
      method: "plugin.import_clipboard",
      params: { workspace_id: "w-00", html: "<html></html>" },
    });
    expect(calls[3]).toEqual({
      method: "plugin.import_clipboard",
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

  // 覆盖：权限方法参数与返回值（含声明清单与目录浏览）。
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
      if (
        method === "permission.set_network" ||
        method === "permission.set_workspace" ||
        method === "permission.set_quota"
      ) {
        return { record };
      }
      if (method === "permission.list_dirs") {
        return { dirs: ["notes/sub"] };
      }
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.getPermission("w-00", "local.alpha")).toEqual({
      record,
      declared: {
        network: [networkItem],
        workspace: [{ access: "read", reason: "读取笔记" }],
      },
    });
    expect(await api.setPermissionNetwork("w-00", "local.alpha", "api.example.com", true)).toEqual(
      record,
    );
    expect(await api.setPermissionWorkspace("w-00", "local.alpha", "read", "notes", true)).toEqual(
      record,
    );
    expect(await api.setPermissionQuota("w-00", "local.alpha", 512)).toEqual(record);
    expect(await api.listWorkspaceDirectories("w-00", "notes")).toEqual(["notes/sub"]);

    expect(calls[0]).toEqual({
      method: "permission.get",
      params: { workspace_id: "w-00", plugin_id: "local.alpha" },
    });
    expect(calls[1]).toEqual({
      method: "permission.set_network",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        host: "api.example.com",
        allowed: true,
      },
    });
    expect(calls[2]).toEqual({
      method: "permission.set_workspace",
      params: {
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        access: "read",
        path: "notes",
        allowed: true,
      },
    });
    expect(calls[3]).toEqual({
      method: "permission.set_quota",
      params: { workspace_id: "w-00", plugin_id: "local.alpha", quota_mb: 512 },
    });
    expect(calls[4]).toEqual({
      method: "permission.list_dirs",
      params: { workspace_id: "w-00", path: "notes" },
    });
  });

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
    expect(await api.getLanguage()).toBeNull();
    expect(await api.setLanguage("en")).toBe("en");
    await api.setUiLabels({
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
      if (method === "workspace.set_open_on_startup") {
        return { workspace: { workspace_id: "w-00", open_on_startup: true } };
      }
      if (method === "workspace.data_report") {
        return { report };
      }
      if (method === "workspace.residual_list") {
        return { report: residual };
      }
      if (
        method === "workspace.reset_config" ||
        method === "workspace.delete_storage" ||
        method === "workspace.clear_auth"
      ) {
        return { freed_bytes: 12 };
      }
      if (method === "workspace.residual_cleanup_all") {
        return { freed_bytes: 30, plugin_count: 2 };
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
      if (method === "source.mount_list") {
        return { sources: [mountSource] };
      }
      if (method === "source.mount_register" || method === "source.mount_rescan") {
        return { source: mountSource };
      }
      if (method === "source.mount_remove") {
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
      return {};
    });
    const api = createHostApi(transport);
    expect(await api.setWorkspaceOpenOnStartup("w-00", true)).toMatchObject({
      open_on_startup: true,
    });
    expect(await api.getWorkspaceDataReport("w-00")).toEqual(report);
    expect(await api.listResiduals("w-00")).toEqual(residual);
    expect(await api.resetPluginConfig("w-00", "local.alpha")).toBe(12);
    expect(await api.deletePluginStorage("w-00", "local.alpha")).toBe(12);
    expect(await api.clearPluginAuth("w-00", "local.alpha")).toBe(12);
    expect(await api.cleanupResiduals("w-00")).toEqual({ freed_bytes: 30, plugin_count: 2 });
    expect(
      await api.queryLogs({
        log_type: "system",
        levels: ["error"],
        workspace_id: "w-00",
        plugin_id: "local.alpha",
        offset: 20,
        limit: 50,
      }),
    ).toEqual(logResult);
    expect(await api.exportLogs({ log_type: "startup", levels: ["warn"] })).toEqual({
      path: "/logs/exports/e.jsonl",
      count: 2,
      bytes: 20,
    });
    expect(await api.cleanupLogs({ log_type: "usage", before_date: "2026-12-01" })).toEqual({
      deleted_files: 1,
      freed_bytes: 10,
    });
    expect(await api.listCache()).toEqual(cacheReport);
    expect(await api.cleanCache(["sid1"], false)).toEqual({ removed_sessions: 1, freed_bytes: 8 });
    expect(await api.cleanCache([], true)).toEqual({ removed_sessions: 1, freed_bytes: 8 });
    expect(await api.getSettings()).toEqual(settings);
    expect(
      await api.setSettings({ startup_mode: "open_control_center", batch_startup_enabled: false }),
    ).toEqual(settings);
    expect(await api.listMountSources()).toEqual([mountSource]);
    expect(await api.registerMountSource("/tmp/dev")).toEqual(mountSource);
    expect(await api.rescanMountSource(mountSource.source_id)).toEqual(mountSource);
    expect(await api.removeMountSource(mountSource.source_id)).toBe(true);
    await api.notifyClick("n-1");
    await api.notifyDismiss("n-2");
    expect(await api.confirmRespond("n-3", true)).toBe(true);
    expect(await api.resolvePluginFault("n-5", "restart")).toBe(true);
    await api.openDevtools("control");
    expect(await api.pickDirectory("选择目录")).toBe("/tmp/selected");

    expect(calls).toEqual([
      {
        method: "workspace.set_open_on_startup",
        params: { workspace_id: "w-00", open_on_startup: true },
      },
      { method: "workspace.data_report", params: { workspace_id: "w-00" } },
      { method: "workspace.residual_list", params: { workspace_id: "w-00" } },
      {
        method: "workspace.reset_config",
        params: { workspace_id: "w-00", plugin_id: "local.alpha" },
      },
      {
        method: "workspace.delete_storage",
        params: { workspace_id: "w-00", plugin_id: "local.alpha" },
      },
      {
        method: "workspace.clear_auth",
        params: { workspace_id: "w-00", plugin_id: "local.alpha" },
      },
      { method: "workspace.residual_cleanup_all", params: { workspace_id: "w-00" } },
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
      { method: "source.mount_list", params: {} },
      { method: "source.mount_register", params: { path: "/tmp/dev" } },
      {
        method: "source.mount_rescan",
        params: { source_id: mountSource.source_id },
      },
      {
        method: "source.mount_remove",
        params: { source_id: mountSource.source_id },
      },
      { method: "notify.click", params: { notification_id: "n-1" } },
      { method: "notify.dismiss", params: { notification_id: "n-2" } },
      { method: "confirm.respond", params: { request_id: "n-3", confirmed: true } },
      { method: "fault.resolve", params: { fault_id: "n-5", action: "restart" } },
      { method: "internal.open_devtools", params: { window_label: "control" } },
      { method: "dialog.pick_directory", params: { title: "选择目录" } },
    ]);
  });
});
