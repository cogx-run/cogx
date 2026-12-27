// 控制中心路由状态单元测试：每域标签组隔离、无工作区守卫、关闭相邻激活与拖动排序。

import { describe, expect, test } from "bun:test";
import type { HostClient } from "@cogx/ui-api";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { makeWorkspace } from "@src/test-support/fixtures";
import { createControlStore } from "@src/control/store";

// 构造宿主客户端替身：工作区列表可配置，其余数据切片返回空结果。
function createClient(workspaces: WorkspaceView[] = []): HostClient {
  const client = {
    api: {
      onPush: () => () => {},
      workspace: {
        list: async () => ({ workspaces }),
      },
      plugin: {
        list: async () => ({ plugins: [] }),
        runtime: {
          list: async () => ({ instances: [] }),
        },
      },
      permission: {
        list: async () => ({ records: [] }),
      },
      data: {
        report: async () => ({ report: null }),
      },
      preset: {
        list: async () => ({ presets: [] }),
      },
      dock: {
        get: async () => ({
          dock: { detached: false, edge: "left", items: [], hidden: [] },
        }),
      },
      theme: {
        list: async () => ({ themes: [], base_preview: null }),
      },
      settings: {
        get: async () => ({ settings: null }),
      },
      ui: {
        list: async () => ({ uis: [] }),
      },
      source: {
        mount: {
          list: async () => ({ sources: [] }),
        },
      },
    },
    onOpen: () => {},
    dispose: () => {},
  };
  return client as unknown as HostClient;
}

// 构造可注入推送的宿主客户端替身：返回客户端与按事件名触发 onPush 的辅助函数。
function createPushableClient(workspaces: WorkspaceView[]): {
  client: HostClient;
  push: (event: string, data: JsonValue) => void;
} {
  const client = createClient(workspaces);
  let handler: ((event: string, data: JsonValue) => void) | null = null;
  const api = (
    client as unknown as {
      api: { onPush: (fn: (event: string, data: JsonValue) => void) => () => void };
    }
  ).api;
  api.onPush = (fn) => {
    handler = fn;
    return () => {
      handler = null;
    };
  };
  return {
    client,
    push: (event, data) => {
      handler?.(event, data);
    },
  };
}

describe("control store", () => {
  // 覆盖：初始进入全局管理并自动打开默认页面标签。
  test("starts with default global tab", () => {
    const store = createControlStore(createClient());
    expect(store.domain.value).toBe("global");
    expect(store.activeMenu.value).toBe("workspaces");
    expect(store.tabs.value).toEqual([{ menu: "workspaces" }]);
    store.events.dispose();
  });

  // 覆盖：不同域与不同工作区各自维护标签组，切回时恢复标签与激活项。
  test("keeps separate tab groups per domain and workspace", () => {
    const store = createControlStore(createClient());
    store.openWorkspaceDomain("w-00", "prefs");
    expect(store.domain.value).toBe("workspace");
    expect(store.tabs.value).toEqual([{ menu: "prefs" }]);
    store.selectMenu("theme");
    expect(store.tabs.value).toEqual([{ menu: "prefs" }, { menu: "theme" }]);
    store.switchDomain("global");
    expect(store.tabs.value).toEqual([{ menu: "workspaces" }]);
    store.openWorkspaceDomain("w-01", "prefs");
    expect(store.tabs.value).toEqual([{ menu: "prefs" }]);
    store.switchDomain("workspace", "w-00");
    expect(store.tabs.value).toEqual([{ menu: "prefs" }, { menu: "theme" }]);
    expect(store.activeMenu.value).toBe("theme");
    store.events.dispose();
  });

  // 覆盖：工作区域未选中工作区时点击菜单不创建空标签；刷新后选中工作区才打开默认标签。
  test("ignores workspace menu selection without selected workspace", async () => {
    const store = createControlStore(createClient([makeWorkspace("w-00")]));
    store.switchDomain("workspace");
    expect(store.tabs.value).toEqual([]);
    expect(store.activeMenu.value).toBe("");
    store.selectMenu("prefs");
    expect(store.tabs.value).toEqual([]);
    await store.refreshWorkspaces(null);
    expect(store.selectedWorkspaceId.value).toBe("w-00");
    expect(store.tabs.value).toEqual([{ menu: "prefs" }]);
    expect(store.activeMenu.value).toBe("prefs");
    store.events.dispose();
  });

  // 覆盖：关闭激活标签优先激活右侧相邻，其次左侧；关闭非激活标签保持当前激活。
  test("closes active tab and activates neighbor", () => {
    const store = createControlStore(createClient());
    store.selectMenu("appearance");
    store.selectMenu("system");
    store.closeTab("workspaces");
    expect(store.activeMenu.value).toBe("system");
    expect(store.tabs.value.map((tab) => tab.menu)).toEqual(["appearance", "system"]);
    store.closeTab("system");
    expect(store.activeMenu.value).toBe("appearance");
    store.closeTab("appearance");
    expect(store.activeMenu.value).toBe("");
    expect(store.tabs.value).toEqual([]);
    store.events.dispose();
  });

  // 覆盖：拖动排序按给定顺序重排，未知标识被忽略，缺失标签追加到末尾。
  test("reorders tabs and appends missing", () => {
    const store = createControlStore(createClient());
    store.selectMenu("appearance");
    store.selectMenu("system");
    store.reorderTabs(["system", "workspaces", "unknown"]);
    expect(store.tabs.value.map((tab) => tab.menu)).toEqual(["system", "workspaces", "appearance"]);
    store.events.dispose();
  });

  // 覆盖：settings-open 在早期初始化途中到达时，仍切到目标工作区设置页，不被工作区列表刷新覆盖。
  test("opens target workspace settings from settings-open push", async () => {
    const { client, push } = createPushableClient([makeWorkspace("w-00"), makeWorkspace("w-01")]);
    const store = createControlStore(client);
    const pending = store.initialize(store.selectedWorkspaceId.value);
    push("settings-open", { workspace_id: "w-01", plugin_id: null, panel: "prefs" });
    await pending;
    expect(store.domain.value).toBe("workspace");
    expect(store.selectedWorkspaceId.value).toBe("w-01");
    expect(store.activeMenu.value).toBe("prefs");
    expect(store.tabs.value).toEqual([{ menu: "prefs" }]);
    store.events.dispose();
  });
});
