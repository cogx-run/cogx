// 工作区主窗入口：浮动程序坞 + 多 iframe 保活插件视口 + 分屏预设嵌入视图 + 空首页。
// 蓝图位置：frontend/views/workspace.html → /src/pages/workspace/main.ts

import "../../style/globals.css";
import type { DockConfig } from "@shared/types/DockConfig";
import type { DockItem } from "@shared/types/DockItem";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetView } from "@shared/types/PresetView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@host-api/client";
import { createHostClient } from "@host-api/client";
import { errorMessage } from "@host-api/error";
import { initializeHostLanguage } from "@src/i18n/host-language";
import { t } from "@src/i18n";
import { WorkspaceFrames } from "@src/pages/workspace/frames";
import {
  pickInitialActiveView,
  pushPresetFocusId,
  pushWorkspaceId,
  shouldKeepPluginView,
  shouldKeepPresetView,
} from "@src/pages/workspace/active-view";
import type { ActiveView } from "@src/pages/workspace/active-view";
import { renderDock } from "@src/ui/dock";
import { findPluginById, findPresetById } from "@src/ui/lookup";
import { createNoticeBar } from "@src/ui/notice";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { hashTextIconColor } from "@src/ui/icon";
import { renderPresetViewport } from "@src/ui/preset-view";

// 侧边程序坞宽度 72px，内容区额外留 16px 间距。
const DOCK_PADDING_LEFT = 88;

const EMPTY_DOCK: DockConfig = { detached: false, edge: "left", items: [], hidden: [] };

// 挂载工作区主窗界面并接入插件、预设与程序坞推送。
function mountWorkspacePage(client: HostClient, root: HTMLElement, workspaceId: string): void {
  const { api, transport } = client;
  // 工作区主题色按短 ID 哈希映射到固定色板，与插件文字图标规则一致。
  const themeColor = hashTextIconColor(workspaceId);
  let plugins: PluginView[] = [];
  let presets: PresetView[] = [];
  let dockConfig: DockConfig = EMPTY_DOCK;
  let activeView: ActiveView = null;

  root.className = "relative h-screen w-screen overflow-hidden bg-slate-50 text-sm text-slate-900";
  clearElement(root);

  const content = createElement("div", "flex h-full min-w-0 flex-col");
  content.dataset["content"] = "true";
  content.style.paddingLeft = `${DOCK_PADDING_LEFT}px`;
  const header = createElement(
    "header",
    "flex h-11 shrink-0 items-center justify-between border-b border-slate-200 bg-white px-3",
  );
  header.style.borderBottomColor = themeColor;
  header.style.borderBottomWidth = "2px";
  const headerTitle = createElement("span", "truncate text-xs font-medium text-slate-700", "CogX");
  const closeButton = createElement(
    "button",
    "hidden rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-rose-400 hover:text-rose-600",
    t("workspacePage.closePlugin"),
  );
  header.appendChild(headerTitle);
  header.appendChild(closeButton);
  const noticeBar = createNoticeBar(
    "shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1 text-[11px] text-amber-700",
  );
  const viewport = createElement("div", "relative min-h-0 flex-1 overflow-hidden bg-white");
  const frames = new WorkspaceFrames(viewport);
  content.appendChild(header);
  content.appendChild(noticeBar.element);
  content.appendChild(viewport);
  root.appendChild(content);

  // 浮动程序坞：position fixed 覆盖在内容与 iframe 之上，不占据页面布局。
  const dockHost = createElement(
    "aside",
    "fixed bottom-0 left-0 top-0 z-50 flex w-[72px] flex-col items-center gap-2 overflow-y-auto border-r border-slate-200 bg-white/95 px-2 py-2 shadow-sm backdrop-blur",
  );
  dockHost.dataset["dockHost"] = "true";
  dockHost.style.borderRightColor = themeColor;
  root.appendChild(dockHost);

  const emptyHome = createElement(
    "div",
    "absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-white p-6 text-center",
  );
  emptyHome.dataset["emptyHome"] = "true";
  const emptyTitle = createElement(
    "h2",
    "text-base font-semibold text-slate-800",
    t("workspacePage.emptyTitle"),
  );
  const emptyDesc = createElement(
    "p",
    "max-w-md text-xs text-slate-500",
    t("workspacePage.emptyDesc"),
  );
  emptyHome.appendChild(emptyTitle);
  emptyHome.appendChild(emptyDesc);
  viewport.appendChild(emptyHome);

  // 语言切换后刷新静态文案并重绘标题、程序坞与预设占位。
  function applyTranslations(): void {
    closeButton.textContent = t("workspacePage.closePlugin");
    emptyTitle.textContent = t("workspacePage.emptyTitle");
    emptyDesc.textContent = t("workspacePage.emptyDesc");
  }

  function pluginById(pluginId: string): PluginView | null {
    return findPluginById(plugins, pluginId);
  }

  function presetById(presetId: string): PresetView | null {
    return findPresetById(presets, presetId);
  }

  function renderDockBar(): void {
    dockHost.style.display = dockConfig.detached ? "none" : "flex";
    content.style.paddingLeft = dockConfig.detached ? "0px" : `${DOCK_PADDING_LEFT}px`;
    renderDock(dockHost, {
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
      headerTitle.textContent = plugin?.title ?? "CogX";
      closeButton.className =
        "rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-rose-400 hover:text-rose-600";
      return;
    }
    if (activeView?.kind === "preset") {
      const preset = presetById(activeView.presetId);
      headerTitle.textContent = preset?.name ?? t("workspacePage.presetFallback");
      closeButton.className = "hidden";
      return;
    }
    headerTitle.textContent = "CogX";
    closeButton.className = "hidden";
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
    emptyHome.style.display = activeView === null ? "flex" : "none";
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
      const [nextPlugins, nextPresets, nextDock] = await Promise.all([
        api.plugin.list(workspaceId),
        api.preset.list(workspaceId),
        api.dock.get(workspaceId),
      ]);
      plugins = nextPlugins;
      presets = nextPresets;
      dockConfig = nextDock;
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    reconcileViews();
    renderActiveView();
  }

  async function saveDockItems(items: DockItem[]): Promise<void> {
    try {
      dockConfig = await api.dock.save(workspaceId, { ...dockConfig, items });
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    await refreshData();
  }

  async function selectPlugin(plugin: PluginView): Promise<void> {
    noticeBar.setNotice(null);
    let updated: PluginView | null = null;
    try {
      updated = await api.plugin.open(workspaceId, plugin.plugin_id);
    } catch {
      // 唤醒失败由宿主弹通知窗说明原因，这里不重复提示。
      return;
    }
    await refreshData();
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
      updated = await api.preset.open(workspaceId, preset.preset_id);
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
      await api.preset.reopenSlot(workspaceId, presetId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refreshData();
  }

  async function openPluginForReason(pluginId: string): Promise<void> {
    try {
      await api.plugin.open(workspaceId, pluginId);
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
      await api.plugin.close(workspaceId, pluginId);
    } catch (error) {
      noticeBar.setNotice(errorMessage(error));
      return;
    }
    frames.removeFrame(pluginId);
    activeView = null;
    await refreshData();
  }

  closeButton.addEventListener("click", () => {
    void closeCurrent();
  });

  api.onPush((event: string, data: JsonValue) => {
    if (event === "language-changed") {
      noticeBar.setNotice(null);
      applyTranslations();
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
function boot(): void {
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
  initializeHostLanguage(client);
  mountWorkspacePage(client, root, workspaceId);
}

try {
  boot();
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = t("workspacePage.bootFailed", { message: errorMessage(error) });
  }
  console.error("[cogx] workspace boot failed", error);
}
