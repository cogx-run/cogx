// CogX 独立 Dock 窗口入口：程序坞浮窗，点击图标唤起插件或分屏预设，拖拽排序写入 dock.json。

import "../../style/globals.css";
import type { DockConfig } from "@shared/types/DockConfig";
import type { DockItem } from "@shared/types/DockItem";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetView } from "@shared/types/PresetView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { installDevtoolsButton } from "@src/ui/devtools";
import { renderDock } from "@src/ui/dock";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { hashTextIconColor } from "@src/ui/icon";

const EMPTY_DOCK: DockConfig = { detached: true, edge: "left", items: [], hidden: [] };

// 挂载独立程序坞页面并接入插件、预设与 Dock 配置推送。
function mountDockPage(): void {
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
  initializeHostLanguage(client);
  const { api, transport } = client;
  installDevtoolsButton(api, "dock");
  let plugins: PluginView[] = [];
  let presets: PresetView[] = [];
  let dock: DockConfig = EMPTY_DOCK;
  const bar = createElement(
    "div",
    "flex h-screen w-screen flex-col items-center gap-2 overflow-y-auto bg-white px-2 py-2",
  );
  bar.style.borderRightColor = hashTextIconColor(workspaceId);
  bar.style.borderRightWidth = "2px";
  root.appendChild(bar);
  const noticeBox = createElement(
    "div",
    "fixed bottom-1 left-1 right-1 z-50 hidden rounded bg-amber-50 px-2 py-1 text-[10px] text-amber-700",
  );
  root.appendChild(noticeBox);

  function setNotice(message: string | null): void {
    if (message === null || message.length === 0) {
      noticeBox.className = "hidden";
      noticeBox.textContent = "";
      return;
    }
    noticeBox.className =
      "fixed bottom-1 left-1 right-1 z-50 rounded bg-amber-50 px-2 py-1 text-[10px] text-amber-700";
    noticeBox.textContent = message;
  }

  function render(): void {
    renderDock(bar, {
      plugins,
      presets,
      dock,
      activePluginId: null,
      activePresetId: null,
      onSelectPlugin: (plugin) => {
        setNotice(null);
        void api.openPlugin(workspaceId, plugin.plugin_id).catch(() => {
          // 唤醒失败由宿主通知窗反馈。
        });
      },
      onSelectPreset: (preset) => {
        setNotice(null);
        void api.openPreset(workspaceId, preset.preset_id).catch((error: unknown) => {
          setNotice(errorMessage(error));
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
      dock = await api.saveDock(workspaceId, { ...dock, items });
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    await refresh();
  }

  async function refresh(): Promise<void> {
    try {
      const [nextPlugins, nextPresets, nextDock] = await Promise.all([
        api.listPlugins(workspaceId),
        api.listPresets(workspaceId),
        api.getDock(workspaceId),
      ]);
      plugins = nextPlugins;
      presets = nextPresets;
      dock = nextDock;
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    render();
  }

  api.onPush((event: string, _data: JsonValue) => {
    if (event === "language-changed") {
      setNotice(null);
      render();
      return;
    }
    if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
      void refresh();
    }
  });
  transport.addOnOpen(() => {
    void refresh();
  });
  void refresh();
}

try {
  mountDockPage();
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("dockPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] dock boot failed", error);
}
