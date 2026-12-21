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
import { DockKeepalive } from "@src/pages/workspace/keepalive";
import { installDevtoolsButton } from "@src/ui/devtools";
import { renderDock } from "@src/ui/dock";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";
import { hashTextIconColor } from "@src/ui/icon";
import { renderPresetViewport } from "@src/ui/preset-view";

/// 当前激活视图：普通插件 iframe、嵌入主窗的分屏预设或空首页。
type ActiveView =
  | { kind: "plugin"; pluginId: string }
  | { kind: "preset"; presetId: string }
  | null;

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
  let notice: string | null = null;
  const frames = new Map<string, HTMLIFrameElement>();
  const keepalive = new DockKeepalive();
  const presetContainers = new Map<string, HTMLElement>();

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
  const noticeBox = createElement(
    "div",
    "hidden shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1 text-[11px] text-amber-700",
  );
  const viewport = createElement("div", "relative min-h-0 flex-1 overflow-hidden bg-white");
  content.appendChild(header);
  content.appendChild(noticeBox);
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

  function setNotice(message: string | null): void {
    notice = message;
    if (message === null || message.length === 0) {
      noticeBox.className = "hidden shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1";
      noticeBox.textContent = "";
      return;
    }
    noticeBox.className =
      "shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1 text-[11px] text-amber-700";
    noticeBox.textContent = notice;
  }

  function pluginById(pluginId: string): PluginView | null {
    for (const plugin of plugins) {
      if (plugin.plugin_id === pluginId) {
        return plugin;
      }
    }
    return null;
  }

  function presetById(presetId: string): PresetView | null {
    for (const preset of presets) {
      if (preset.preset_id === presetId) {
        return preset;
      }
    }
    return null;
  }

  function removeFrame(pluginId: string): void {
    const frame = frames.get(pluginId);
    if (frame !== undefined) {
      frame.remove();
      frames.delete(pluginId);
    }
    keepalive.remove(pluginId);
  }

  function createFrame(plugin: PluginView): HTMLIFrameElement {
    const frame = document.createElement("iframe");
    frame.className = "absolute inset-0 h-full w-full border-0 bg-white";
    frame.title = plugin.title;
    frame.dataset["pluginId"] = plugin.plugin_id;
    frame.src = `http://${plugin.domain}:${window.location.port}/`;
    frame.style.display = "none";
    viewport.appendChild(frame);
    frames.set(plugin.plugin_id, frame);
    return frame;
  }

  // 懒创建或复用普通插件视图 iframe；超出保活上限回收最久未用的非当前页。
  function mountPluginFrame(plugin: PluginView): void {
    const existing = frames.get(plugin.plugin_id);
    if (existing !== undefined) {
      existing.title = plugin.title;
      keepalive.touch(plugin.plugin_id);
      return;
    }
    createFrame(plugin);
    keepalive.touch(plugin.plugin_id);
    const activePluginId = activeView?.kind === "plugin" ? activeView.pluginId : null;
    const evicted = keepalive.pickEviction(activePluginId);
    if (evicted !== null) {
      removeFrame(evicted);
    }
  }

  function ensurePresetContainer(presetId: string): HTMLElement {
    const existing = presetContainers.get(presetId);
    if (existing !== undefined) {
      return existing;
    }
    const container = createElement("div", "absolute inset-0 hidden overflow-hidden");
    container.dataset["presetContainer"] = presetId;
    container.style.display = "none";
    viewport.appendChild(container);
    presetContainers.set(presetId, container);
    return container;
  }

  function removePresetContainer(presetId: string): void {
    const container = presetContainers.get(presetId);
    if (container !== undefined) {
      container.remove();
      presetContainers.delete(presetId);
    }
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
        mountPluginFrame(plugin);
        const frame = frames.get(plugin.plugin_id);
        if (frame !== undefined) {
          frame.style.display = "block";
        }
      }
    }
    if (activeView?.kind === "preset") {
      const preset = presetById(activeView.presetId);
      if (preset !== null) {
        const container = ensurePresetContainer(preset.preset_id);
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
    const ids = Array.from(frames.keys());
    for (const pluginId of ids) {
      const plugin = pluginById(pluginId);
      const keep =
        plugin !== null &&
        plugin.installed &&
        plugin.favorited &&
        plugin.enabled &&
        plugin.running &&
        plugin.running_preset_id === null &&
        plugin.running_mode !== "solo";
      if (!keep) {
        removeFrame(pluginId);
      }
    }
    const presetIds = Array.from(presetContainers.keys());
    for (const presetId of presetIds) {
      const preset = presetById(presetId);
      const keep = preset !== null && preset.running && preset.running_place === "embedded";
      if (!keep) {
        removePresetContainer(presetId);
      }
    }
    if (activeView?.kind === "plugin") {
      if (!frames.has(activeView.pluginId)) {
        activeView = null;
      }
    }
    if (activeView?.kind === "preset") {
      const preset = presetById(activeView.presetId);
      if (preset === null || !preset.running || preset.running_place !== "embedded") {
        activeView = null;
      }
    }
    if (activeView === null) {
      for (const preset of presets) {
        if (preset.running && preset.running_place === "embedded") {
          activeView = { kind: "preset", presetId: preset.preset_id };
          break;
        }
      }
    }
    if (activeView === null) {
      for (const plugin of plugins) {
        if (
          plugin.installed &&
          plugin.favorited &&
          plugin.enabled &&
          plugin.running &&
          plugin.running_preset_id === null &&
          plugin.running_mode !== "solo"
        ) {
          activeView = { kind: "plugin", pluginId: plugin.plugin_id };
          break;
        }
      }
    }
  }

  async function refreshData(): Promise<void> {
    try {
      const [nextPlugins, nextPresets, nextDock] = await Promise.all([
        api.listPlugins(workspaceId),
        api.listPresets(workspaceId),
        api.getDock(workspaceId),
      ]);
      plugins = nextPlugins;
      presets = nextPresets;
      dockConfig = nextDock;
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    reconcileViews();
    renderActiveView();
  }

  async function saveDockItems(items: DockItem[]): Promise<void> {
    try {
      dockConfig = await api.saveDock(workspaceId, { ...dockConfig, items });
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    await refreshData();
  }

  async function selectPlugin(plugin: PluginView): Promise<void> {
    setNotice(null);
    let updated: PluginView | null = null;
    try {
      updated = await api.openPlugin(workspaceId, plugin.plugin_id);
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
    setNotice(null);
    let updated: PresetView | null = null;
    try {
      updated = await api.openPreset(workspaceId, preset.preset_id);
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    await refreshData();
    if (updated.running_place !== "window") {
      activeView = { kind: "preset", presetId: preset.preset_id };
    }
    renderActiveView();
  }

  async function reopenSlot(presetId: string, pluginId: string): Promise<void> {
    setNotice(null);
    try {
      await api.reopenPresetSlot(workspaceId, presetId, pluginId);
    } catch {
      // 失败原因已由宿主通知窗反馈。
    }
    await refreshData();
  }

  async function openPluginForReason(pluginId: string): Promise<void> {
    try {
      await api.openPlugin(workspaceId, pluginId);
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
    setNotice(null);
    try {
      await api.closePlugin(workspaceId, pluginId);
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    removeFrame(pluginId);
    activeView = null;
    await refreshData();
  }

  closeButton.addEventListener("click", () => {
    void closeCurrent();
  });

  api.onPush((event: string, data: JsonValue) => {
    if (event === "language-changed") {
      setNotice(null);
      applyTranslations();
      renderActiveView();
      return;
    }
    if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
      let changedWorkspace: string | null = null;
      if (typeof data === "object" && data !== null && !Array.isArray(data)) {
        const value = data["workspace_id"];
        if (typeof value === "string") {
          changedWorkspace = value;
        }
      }
      if (changedWorkspace === null || changedWorkspace === workspaceId) {
        void refreshData();
      }
      return;
    }
    if (event === "preset-focus") {
      if (typeof data === "object" && data !== null && !Array.isArray(data)) {
        const changedWorkspace = data["workspace_id"];
        const presetId = data["preset_id"];
        if (
          changedWorkspace === workspaceId &&
          typeof presetId === "string" &&
          presetId.length > 0
        ) {
          activeView = { kind: "preset", presetId };
          void refreshData();
        }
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
  installDevtoolsButton(client.api, `workspace-${workspaceId}`);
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
