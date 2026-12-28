// 控制中心路由状态单元测试：菜单直接切换单页、按域/工作区记忆菜单与 settings-open 定位。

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
  // 覆盖：初始进入全局管理并显示默认页面。
  test("starts with default global page", () => {
    const store = createControlStore(createClient());
    expect(store.domain.value).toBe("global");
    expect(store.activeMenu.value).toBe("workspaces");
    store.events.dispose();
  });

  // 覆盖：菜单直接切换页面，没有标签累积；切回上下文时恢复上次菜单。
  test("switches pages directly and remembers last menu per context", () => {
    const store = createControlStore(createClient());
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
    store.events.dispose();
  });

  // 覆盖：工作区域未选中工作区时点击菜单不切页；刷新后选中工作区再显示默认菜单。
  test("ignores workspace menu selection without selected workspace", async () => {
    const store = createControlStore(createClient([makeWorkspace("w-00")]));
    store.switchDomain("workspace");
    expect(store.activeMenu.value).toBe("");
    store.selectMenu("prefs");
    expect(store.activeMenu.value).toBe("");
    await store.refreshWorkspaces(null);
    expect(store.selectedWorkspaceId.value).toBe("w-00");
    expect(store.activeMenu.value).toBe("prefs");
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
    store.events.dispose();
  });
});
