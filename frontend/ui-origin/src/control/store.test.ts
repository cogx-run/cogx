// 控制中心路由状态单元测试：菜单直接切换单页、按域/工作区记忆菜单与 settings-open 定位。

import { describe, expect, test } from "bun:test";
import type { HostClient } from "@cogx/ui-api";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { makeWorkspace } from "@src/test-support/fixtures";
import { createControlStore } from "@src/control/store";

type PushHandler = (data: unknown) => void;

// 构造宿主客户端替身：工作区列表可配置，其余数据切片返回空结果，并支持按事件触发推送。
function createClient(workspaces: WorkspaceView[] = []): {
  client: HostClient;
  push: (event: string, data: unknown) => void;
} {
  const handlers = new Map<string, Set<PushHandler>>();
  const client = {
    api: {
      workspace: {
        list: async () => ({ items: workspaces }),
      },
      plugin: {
        list: async () => ({
          items: [],
          sources: [],
          category_counts: { private: 0, added: 0, missing: 0, not_added: 0 },
          page: 1,
          page_size: 200,
          total: 0,
          has_more: false,
        }),
        instances: {
          list: async () => ({ items: [] }),
        },
      },
      permission: {
        list: async () => ({ items: [] }),
      },
      data: {
        report: async () => ({ report: null }),
      },
      preset: {
        list: async () => ({ items: [] }),
      },
      dock: {
        get: async () => ({
          dock: {
            detached: false,
            edge: "left",
            items: [],
            hidden: [],
            transparent: true,
            titlebar: false,
          },
        }),
      },
      theme: {
        list: async () => ({ items: [], base_preview: null }),
      },
      settings: {
        get: async () => ({ settings: null }),
      },
      ui: {
        list: async () => ({ items: [] }),
      },
      source: {
        list: async () => ({ items: [] }),
      },
    },
    onOpen: () => {},
    onPush: (event: string, handler: PushHandler) => {
      let set = handlers.get(event);
      if (set === undefined) {
        set = new Set();
        handlers.set(event, set);
      }
      set.add(handler);
      return () => {
        handlers.get(event)?.delete(handler);
      };
    },
    dispose: () => {},
  };
  return {
    client: client as unknown as HostClient,
    push: (event, data) => {
      for (const handler of handlers.get(event) ?? []) {
        handler(data);
      }
    },
  };
}

describe("control store", () => {
  // 覆盖：初始进入全局管理并显示默认页面。
  test("starts with default global page", () => {
    const { client } = createClient();
    const store = createControlStore(client);
    expect(store.domain.value).toBe("global");
    expect(store.activeMenu.value).toBe("workspaces");
    store.dispose();
  });

  // 覆盖：菜单直接切换页面，没有标签累积；切回上下文时恢复上次菜单。
  test("switches pages directly and remembers last menu per context", () => {
    const { client } = createClient();
    const store = createControlStore(client);
    store.openWorkspaceDomain("w-00", "prefs");
    expect(store.domain.value).toBe("workspace");
    expect(store.activeMenu.value).toBe("prefs");
    store.selectMenu("theme");
    expect(store.activeMenu.value).toBe("theme");
    store.switchDomain("global");
    expect(store.activeMenu.value).toBe("workspaces");
    store.openWorkspaceDomain("w-01", "prefs");
    expect(store.activeMenu.value).toBe("prefs");
    store.switchDomain("workspace", "w-00");
    expect(store.activeMenu.value).toBe("theme");
    store.dispose();
  });

  // 覆盖：工作区域未选中工作区时点击菜单不切页；刷新后选中工作区再显示默认菜单。
  test("ignores workspace menu selection without selected workspace", async () => {
    const { client } = createClient([makeWorkspace("w-00")]);
    const store = createControlStore(client);
    store.switchDomain("workspace");
    expect(store.activeMenu.value).toBe("");
    store.selectMenu("prefs");
    expect(store.activeMenu.value).toBe("");
    await store.refreshWorkspaces(null);
    expect(store.selectedWorkspaceId.value).toBe("w-00");
    expect(store.activeMenu.value).toBe("prefs");
    store.dispose();
  });

  // 覆盖：settings-open 在早期初始化途中到达时，仍切到目标工作区设置页，不被工作区列表刷新覆盖。
  test("opens target workspace settings from settings-open push", async () => {
    const { client, push } = createClient([makeWorkspace("w-00"), makeWorkspace("w-01")]);
    const store = createControlStore(client);
    const pending = store.initialize(store.selectedWorkspaceId.value);
    push("view.settings_requested", { workspace_id: "w-01", plugin_id: null, panel: "prefs" });
    await pending;
    expect(store.domain.value).toBe("workspace");
    expect(store.selectedWorkspaceId.value).toBe("w-01");
    expect(store.activeMenu.value).toBe("prefs");
    store.dispose();
  });
});
