// 工作区数据仓库单元测试：覆盖首次拉取、推送合并刷新与销毁后停止刷新。

import { describe, expect, test } from "bun:test";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api";
import { createWorkspaceStore } from "@src/data/workspace-store";

// 构造可手动触发推送、并统计拉取次数的宿主客户端替身。
function createClient() {
  const handlers = new Map<string, Set<(data: JsonValue) => void>>();
  const counts = { plugins: 0, presets: 0, dock: 0 };
  let openHandler: (() => void) | null = null;
  const client = {
    api: {
      plugin: {
        list: async () => {
          counts.plugins += 1;
          return {
            plugins: [
              {
                plugin_id: "local.demo",
                source: "local",
                plugin_name: "demo",
                installed: true,
                domain: "demo.local.w-00.localhost",
                icon_path: null,
                meta: {
                  title: "Demo",
                  description: "",
                  version: "1.0.0",
                  keywords: [],
                  author: "",
                  icon: null,
                  default_mode: "dock",
                  navbar: false,
                  solo: {
                    width: 400,
                    height: 300,
                    min_width: 200,
                    min_height: 200,
                    titlebar: true,
                    resizable: true,
                    transparent: false,
                  },
                  weblet: null,
                  permissions: { network: [], workspace: [], csp: { static: false } },
                  config: {},
                },
                record: {
                  plugin_id: "local.demo",
                  added: true,
                  enabled: true,
                  auto_reload: false,
                  default_mode: null,
                  navbar: null,
                },
              },
            ],
          };
        },
        instances: {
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
        list: async () => {
          counts.presets += 1;
          return { presets: [] };
        },
      },
      dock: {
        get: async () => {
          counts.dock += 1;
          return {
            dock: {
              detached: false,
              edge: "left",
              items: [],
              hidden: [],
              transparent: true,
              titlebar: false,
            },
          };
        },
      },
    },
    onOpen: (handler: () => void) => {
      openHandler = handler;
      return () => {
        openHandler = null;
      };
    },
    onPush: (event: string, handler: (data: JsonValue) => void) => {
      let set = handlers.get(event);
      if (set === undefined) {
        set = new Set();
        handlers.set(event, set);
      }
      set.add(handler);
      return () => {
        set?.delete(handler);
      };
    },
    dispose: () => {},
  };
  return {
    client: client as unknown as HostClient,
    counts,
    emit: (event: string, data: JsonValue = {}) => {
      for (const handler of handlers.get(event) ?? []) {
        handler(data);
      }
    },
    triggerOpen: () => openHandler?.(),
    handlerCount: () => {
      let total = 0;
      for (const set of handlers.values()) {
        total += set.size;
      }
      return total;
    },
  };
}

// 等待一个宏任务队列，让 50ms 合并定时器与后续拉取执行完成。
async function waitForRefresh(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 90));
}

describe("createWorkspaceStore", () => {
  // 覆盖：首次创建即拉取三类数据，并把插件模型同步到响应式状态。
  test("首次拉取插件、预设与插件坞", async () => {
    const fake = createClient();
    const store = createWorkspaceStore(fake.client, "w-00");
    await waitForRefresh();
    expect(fake.counts.plugins).toBeGreaterThan(0);
    expect(fake.counts.presets).toBe(1);
    expect(fake.counts.dock).toBe(1);
    expect(store.plugins.value).toHaveLength(1);
    expect(store.plugins.value[0]?.title).toBe("Demo");
    await store.refresh();
    expect(fake.counts.presets).toBe(2);
    store.dispose();
  });

  // 覆盖：推送按分片合并刷新（不误刷无关分片），销毁后不再响应推送。
  test("推送按分片刷新并在销毁后停止", async () => {
    const fake = createClient();
    const store = createWorkspaceStore(fake.client, "w-00");
    await store.refresh();
    const before = { ...fake.counts };
    fake.emit("plugins-changed");
    fake.emit("plugins-changed");
    fake.emit("dock-changed");
    await waitForRefresh();
    expect(fake.counts.plugins).toBe(before.plugins + 1);
    expect(fake.counts.dock).toBe(before.dock + 1);
    expect(fake.counts.presets).toBe(before.presets);
    expect(fake.handlerCount()).toBe(3);

    fake.emit("presets-changed");
    await waitForRefresh();
    expect(fake.counts.presets).toBe(before.presets + 1);
    expect(fake.counts.plugins).toBe(before.plugins + 2);

    store.dispose();
    const pluginsAfterDispose = fake.counts.plugins;
    fake.emit("plugins-changed");
    await waitForRefresh();
    expect(fake.counts.plugins).toBe(pluginsAfterDispose);
    expect(fake.handlerCount()).toBe(0);
  });
});
