// 工作区主窗入口：浮动程序坞 + 多 iframe 保活插件视口 + 分屏预设嵌入视图 + 空首页。
// 蓝图位置：frontend/ui-origin/workspace.html → /src/pages/workspace/main.ts

import "../../style/globals.css";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostClient } from "@cogx/ui-api/client";
import { createHostClient } from "@cogx/ui-api/client";
import { errorMessage } from "@cogx/ui-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import {
  pickInitialActiveView,
  pushPresetFocusId,
  pushWorkspaceId,
  shouldKeepPluginView,
  shouldKeepPresetView,
} from "@src/pages/workspace/active-view";
import type { ActiveView } from "@src/pages/workspace/active-view";
import {
  closeWorkspacePlugin,
  loadWorkspaceData,
  openWorkspacePlugin,
  openWorkspacePreset,
  reopenWorkspacePresetSlot,
  saveWorkspaceDock,
} from "@src/pages/workspace/workspace-actions";
import { createWorkspaceShell } from "@src/pages/workspace/workspace-shell";
import { renderDock } from "@src/ui/dock";
import { findPluginById, findPresetById } from "@src/ui/lookup";
import { installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { renderPresetViewport } from "@src/ui/preset-view";

const EMPTY_DOCK: DockConfig = { detached: false, edge: "left", items: [], hidden: [] };

// 挂载工作区主窗界面并接入插件、预设与程序坞推送。
function mountWorkspacePage(client: HostClient, root: HTMLElement, workspaceId: string): void {
  const { api, transport } = client;
  let plugins: PluginViewModel[] = [];
  let presets: PresetView[] = [];
  let dockConfig: DockConfig = EMPTY_DOCK;
  let activeView: ActiveView = null;

  const shell = createWorkspaceShell(root, workspaceId);
  const { frames, noticeBar, viewport } = shell;

  function pluginById(pluginId: string): PluginViewModel | null {
    return findPluginById(plugins, pluginId);
  }

  function presetById(presetId: string): PresetView | null {
    return findPresetById(presets, presetId);
  }

  function renderDockBar(): void {
    shell.setDockDetached(dockConfig.detached);
    renderDock(shell.dockHost, {
      plugins,
      presets,
      dock: dockConfig,
      activePluginId: activeView?.kind === "plugin" ? activeView.pluginId : null,
      activePresetId: activeView?.kind === "preset" ? activeView.presetId : null,
      onSelectPlugin: (plugin) => {
        void selectPlugin(plugin);
      },
      onSelectPreset: (preset) => {
        void selectPreset(preset);
      },
      onReorder: (items) => {
        void saveDockItems(items);
      },
    });
  }

  function renderHeader(): void {
    if (activeView?.kind === "plugin") {
      const plugin = pluginById(activeView.pluginId);
      shell.setHeader(plugin?.title ?? "CogX", true);
      return;
    }
    if (activeView?.kind === "preset") {
      const preset = presetById(activeView.presetId);
      shell.setHeader(preset?.name ?? t("workspacePage.presetFallback"), false);
      return;
    }
    shell.setHeader("CogX", false);
  }

  function renderActiveView(): void {
    // 完全不透明地重排可见性：只有当前视图对应的 iframe 或预设容器可见。
    for (const child of Array.from(viewport.children)) {
      const element = child instanceof HTMLElement ? child : null;
      if (element === null || element.dataset["emptyHome"] === "true") {
        continue;
      }
      let visible = false;
      if (activeView?.kind === "plugin" && child instanceof HTMLIFrameElement) {
        visible = element.dataset["pluginId"] === activeView.pluginId;
      }
      if (activeView?.kind === "preset" && element.dataset["presetContainer"] !== undefined) {
        visible = element.dataset["presetContainer"] === activeView.presetId;
      }
      element.style.display = visible ? "block" : "none";
    }
    if (activeView?.kind === "plugin") {
      const plugin = pluginById(activeView.pluginId);
      if (plugin !== null) {
        frames.mountPluginFrame(plugin, activeView?.kind === "plugin" ? activeView.pluginId : null);
        const frame = frames.frame(plugin.plugin_id);
        if (frame !== undefined) {
          frame.style.display = "block";
        }
      }
    }
    if (activeView?.kind === "preset") {
      const preset = presetById(activeView.presetId);
      if (preset !== null) {
        const container = frames.ensurePresetContainer(preset.preset_id);
        container.style.display = "block";
        renderPresetViewport(container, {
          preset,
          plugins,
          onOpenPlugin: (pluginId) => {
            void openPluginForReason(pluginId);
          },
          onReopenSlot: (pluginId) => {
            void reopenSlot(preset.preset_id, pluginId);
          },
        });
      }
    }
    shell.setEmptyVisible(activeView === null);
    renderHeader();
    renderDockBar();
  }

  // 清理已失效的插件 iframe 与预设容器，保证保活内容与当前状态一致。
  function reconcileViews(): void {
    const ids = frames.pluginIds();
    for (const pluginId of ids) {
      const plugin = pluginById(pluginId);
      if (!shouldKeepPluginView(plugin)) {
        frames.removeFrame(pluginId);
      }
    }
    const presetIds = frames.presetIds();
    for (const presetId of presetIds) {
      const preset = presetById(presetId);
      if (!shouldKeepPresetView(preset)) {
        frames.removePresetContainer(presetId);
      }
    }
    if (activeView?.kind === "plugin") {
      if (!frames.hasFrame(activeView.pluginId)) {
        activeView = null;
      }
    }
    if (activeView?.kind === "preset") {
      const preset = presetById(activeView.presetId);
      if (!shouldKeepPresetView(preset)) {
        activeView = null;
      }
    }
    if (activeView === null) {
      activeView = pickInitialActiveView(presets, plugins);
    }
  }

  async function refreshData(): Promise<void> {
    try {
      const snapshot = await loadWorkspaceData(api, workspaceId);
      plugins = snapshot.plugins;
      presets = snapshot.presets;
      dockConfig = snapshot.dock;
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    reconcileViews();
    renderActiveView();
  }

  async function saveDockItems(items: DockItem[]): Promise<void> {
    try {
      dockConfig = await saveWorkspaceDock(api, workspaceId, dockConfig, items);
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    await refreshData();
  }

  async function selectPlugin(plugin: PluginViewModel): Promise<void> {
    noticeBar.setNotice(null);
    try {
      await openWorkspacePlugin(api, workspaceId, plugin.plugin_id);
    } catch {
      // 唤醒失败由宿主弹通知窗说明原因，这里不重复提示。
      return;
    }
    await refreshData();
    const updated = pluginById(plugin.plugin_id);
    if (updated === null) {
      return;
    }
    if (updated.running_preset_id !== null) {
      const preset = presetById(updated.running_preset_id);
      if (preset !== null && preset.running_place !== "window") {
        activeView = { kind: "preset", presetId: preset.preset_id };
      }
    } else if (updated.running_mode !== "solo") {
      activeView = { kind: "plugin", pluginId: updated.plugin_id };
    }
    renderActiveView();
  }

  async function selectPreset(preset: PresetView): Promise<void> {
    noticeBar.setNotice(null);
    let updated: PresetView | null = null;
    try {
      updated = await openWorkspacePreset(api, workspaceId, preset.preset_id);
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    await refreshData();
    if (updated.running_place !== "window") {
      activeView = { kind: "preset", presetId: preset.preset_id };
    }
    renderActiveView();
  }

  async function reopenSlot(presetId: string, pluginId: string): Promise<void> {
    noticeBar.setNotice(null);
    try {
      await reopenWorkspacePresetSlot(api, workspaceId, presetId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refreshData();
  }

  async function openPluginForReason(pluginId: string): Promise<void> {
    try {
      await openWorkspacePlugin(api, workspaceId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refreshData();
  }

  async function closeCurrent(): Promise<void> {
    if (activeView?.kind !== "plugin") {
      return;
    }
    const pluginId = activeView.pluginId;
    noticeBar.setNotice(null);
    try {
      await closeWorkspacePlugin(api, workspaceId, pluginId);
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    frames.removeFrame(pluginId);
    activeView = null;
    await refreshData();
  }

  shell.closeButton.addEventListener("click", () => {
    void closeCurrent();
  });

  api.onPush((event: string, data: JsonValue) => {
    if (event === "language-changed") {
      noticeBar.setNotice(null);
      shell.applyTranslations();
      renderActiveView();
      return;
    }
    if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
      const changedWorkspace = pushWorkspaceId(data);
      if (changedWorkspace === null || changedWorkspace === workspaceId) {
        void refreshData();
      }
      return;
    }
    if (event === "theme-changed") {
      if (pushWorkspaceId(data) === workspaceId) {
        window.location.reload();
      }
      return;
    }
    if (event === "preset-focus") {
      const presetId = pushPresetFocusId(data, workspaceId);
      if (presetId !== null) {
        activeView = { kind: "preset", presetId };
        void refreshData();
      }
    }
  });

  transport.addOnOpen(() => {
    void refreshData();
  });

  void refreshData();
}

// 入口：校验工作区参数并挂载主窗。
async function boot(): Promise<void> {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  if (workspaceId.length === 0) {
    root.textContent = t("workspacePage.missingWorkspace");
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = t("workspacePage.bootMissingBootstrap");
    return;
  }
  await initializeHostLanguage(client);
  mountWorkspacePage(client, root, workspaceId);
}

void boot().catch((error: unknown) => {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("workspacePage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] workspace boot failed", error);
});
