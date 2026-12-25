// CogX 独立分屏预设窗口入口：按槽位渲染多个插件 iframe 与 Solo 槽状态栏。

import "../../style/globals.css";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createHostClient, errorMessage } from "@cogx/ui-api";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { findPresetById } from "@src/ui/lookup";
import { createNoticeBar } from "@src/ui/notice";
import { renderPresetViewport } from "@src/ui/preset-view";

// 挂载独立分屏预设页面并接入插件与预设推送。
async function mountPresetsPage(): Promise<void> {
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
  await initializeHostLanguage(client);
  const { api, onOpen } = client;
  const viewport = createElement("div", "h-full w-full");
  root.appendChild(viewport);
  const noticeBar = createNoticeBar(
    "fixed bottom-2 left-1/2 z-50 -translate-x-1/2 rounded bg-amber-100 px-3 py-1 text-xs text-amber-800 shadow",
  );
  root.appendChild(noticeBar.element);
  let plugins: PluginViewModel[] = [];
  let presets: PresetView[] = [];

  function currentPreset(): PresetView | null {
    return findPresetById(presets, presetId);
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
        noticeBar.setNotice(null);
        void api.plugin.open({ workspace_id: workspaceId, plugin_id: pluginId }).catch(() => {
          // 唤醒失败由宿主通知窗反馈。
        });
      },
      onReopenSlot: (pluginId) => {
        noticeBar.setNotice(null);
        void api.preset
          .reopen_slot({ workspace_id: workspaceId, preset_id: presetId, plugin_id: pluginId })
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
        loadPluginModels(api, workspaceId),
        api.preset.list({ workspace_id: workspaceId }),
      ]);
      plugins = nextPlugins;
      presets = nextPresets.presets;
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
    if (event === "plugins-changed" || event === "presets-changed") {
      void refresh();
    }
  });
  onOpen(() => {
    void refresh();
  });
  void refresh();
}

void mountPresetsPage().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("presetsPage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] presets boot failed", error);
});
