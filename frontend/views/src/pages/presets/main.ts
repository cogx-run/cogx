// CogX 独立分屏预设窗口入口：按槽位渲染多个插件 iframe 与 Solo 槽状态栏。

import "../../style/globals.css";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetView } from "@shared/types/PresetView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { installDevtoolsButton } from "@src/ui/devtools";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { hashTextIconColor } from "@src/ui/icon";
import { renderPresetViewport } from "@src/ui/preset-view";

// 挂载独立分屏预设页面并接入插件与预设推送。
function mountPresetsPage(): void {
  installContextMenuGuard();
  const root = requireRoot();
  root.className = "h-screen w-screen overflow-hidden bg-slate-200";
  clearElement(root);
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  const presetId = params.get("preset") ?? "";
  if (workspaceId.length === 0 || presetId.length === 0) {
    root.textContent = t("presetsPage.missingParams");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("presetsPage.bootMissingBootstrap");
    return;
  }
  initializeHostLanguage(client);
  const { api, transport } = client;
  installDevtoolsButton(api, `preset-${workspaceId}-${presetId}`);
  const viewport = createElement("div", "h-full w-full");
  viewport.style.borderTop = `2px solid ${hashTextIconColor(workspaceId)}`;
  root.appendChild(viewport);
  const noticeBox = createElement(
    "div",
    "fixed bottom-2 left-1/2 z-50 hidden -translate-x-1/2 rounded bg-amber-100 px-3 py-1 text-xs text-amber-800 shadow",
  );
  root.appendChild(noticeBox);
  let plugins: PluginView[] = [];
  let presets: PresetView[] = [];

  function setNotice(message: string | null): void {
    if (message === null || message.length === 0) {
      noticeBox.className = "hidden";
      noticeBox.textContent = "";
      return;
    }
    noticeBox.className =
      "fixed bottom-2 left-1/2 z-50 -translate-x-1/2 rounded bg-amber-100 px-3 py-1 text-xs text-amber-800 shadow";
    noticeBox.textContent = message;
  }

  function currentPreset(): PresetView | null {
    for (const preset of presets) {
      if (preset.preset_id === presetId) {
        return preset;
      }
    }
    return null;
  }

  function render(): void {
    const preset = currentPreset();
    if (preset === null) {
      viewport.textContent = "";
      viewport.dataset["skeletonKey"] = "";
      viewport.appendChild(
        createElement(
          "div",
          "flex h-full w-full items-center justify-center text-xs text-slate-500",
          t("presetsPage.empty"),
        ),
      );
      return;
    }
    renderPresetViewport(viewport, {
      preset,
      plugins,
      onOpenPlugin: (pluginId) => {
        setNotice(null);
        void api.openPlugin(workspaceId, pluginId).catch(() => {
          // 唤醒失败由宿主通知窗反馈。
        });
      },
      onReopenSlot: (pluginId) => {
        setNotice(null);
        void api
          .reopenPresetSlot(workspaceId, presetId, pluginId)
          .then(() => refresh())
          .catch(() => {
            // 失败原因已由宿主通知窗反馈。
          });
      },
    });
  }

  async function refresh(): Promise<void> {
    try {
      const [nextPlugins, nextPresets] = await Promise.all([
        api.listPlugins(workspaceId),
        api.listPresets(workspaceId),
      ]);
      plugins = nextPlugins;
      presets = nextPresets;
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
    if (event === "plugins-changed" || event === "presets-changed") {
      void refresh();
    }
  });
  transport.addOnOpen(() => {
    void refresh();
  });
  void refresh();
}

try {
  mountPresetsPage();
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("presetsPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] presets boot failed", error);
}
