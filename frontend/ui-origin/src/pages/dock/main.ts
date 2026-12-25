// CogX 独立 Dock 窗口入口：程序坞浮窗，点击图标唤起插件或分屏预设，拖拽排序写入 dock.json。

import "../../style/globals.css";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { renderDock } from "@src/ui/dock";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { createNoticeBar } from "@src/ui/notice";

const EMPTY_DOCK: DockConfig = { detached: true, edge: "left", items: [], hidden: [] };

// 挂载独立程序坞页面并接入插件、预设与 Dock 配置推送。
async function mountDockPage(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  root.className = "h-screen w-screen overflow-hidden bg-slate-50";
  clearElement(root);
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  if (workspaceId.length === 0) {
    root.textContent = t("dockPage.missingWorkspace");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("dockPage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  const { api, onOpen } = client;
  let plugins: PluginViewModel[] = [];
  let presets: PresetView[] = [];
  let dock: DockConfig = EMPTY_DOCK;
  const bar = createElement(
    "div",
    "flex h-screen w-screen flex-col items-center gap-2 overflow-y-auto bg-white px-2 py-2",
  );
  root.appendChild(bar);
  const noticeBar = createNoticeBar(
    "fixed bottom-1 left-1 right-1 z-50 rounded bg-amber-50 px-2 py-1 text-[10px] text-amber-700",
  );
  root.appendChild(noticeBar.element);

  function render(): void {
    renderDock(bar, {
      plugins,
      presets,
      dock,
      activePluginId: null,
      activePresetId: null,
      onSelectPlugin: (plugin) => {
        noticeBar.setNotice(null);
        void api.plugin
          .open({ workspace_id: workspaceId, plugin_id: plugin.plugin_id })
          .catch(() => {
            // 唤醒失败由宿主通知窗反馈。
          });
      },
      onSelectPreset: (preset) => {
        noticeBar.setNotice(null);
        void api.preset
          .open({ workspace_id: workspaceId, preset_id: preset.preset_id })
          .catch((error: unknown) => {
            noticeBar.setNotice(errorMessage(error));
          });
      },
      onReorder: (items) => {
        void saveOrder(items);
      },
      overflowMore: true,
    });
  }

  async function saveOrder(items: DockItem[]): Promise<void> {
    try {
      const result = await api.dock.set({ workspace_id: workspaceId, dock: { ...dock, items } });
      dock = result.dock;
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    await refresh();
  }

  async function refresh(): Promise<void> {
    try {
      const [nextPlugins, nextPresets, nextDock] = await Promise.all([
        loadPluginModels(api, workspaceId),
        api.preset.list({ workspace_id: workspaceId }),
        api.dock.get({ workspace_id: workspaceId }),
      ]);
      plugins = nextPlugins;
      presets = nextPresets.presets;
      dock = nextDock.dock;
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    render();
  }

  api.onPush((event: string, data: JsonValue) => {
    if (event === "language-changed") {
      noticeBar.setNotice(null);
      render();
      return;
    }
    if (event === "theme-changed") {
      if (
        data !== null &&
        typeof data === "object" &&
        (data as Record<string, unknown>)["workspace_id"] === workspaceId
      ) {
        window.location.reload();
      }
      return;
    }
    if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
      void refresh();
    }
  });
  onOpen(() => {
    void refresh();
  });
  void refresh();
}

void mountDockPage().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("dockPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] dock boot failed", error);
});
