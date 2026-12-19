// 工作区主窗入口：左侧 Dock 栏 + 多 iframe 保活插件视口 + 空首页（白天主题）。
// 蓝图位置：frontend/views/workspace.html → /src/pages/workspace/main.ts

import "../../style/globals.css";
import type { PluginView } from "@shared/types/PluginView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@src/api/client";
import { createHostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { DockKeepalive } from "@src/pages/workspace/keepalive";
import { installDevtoolsButton } from "@src/ui/devtools";
import { clearElement, createElement, installContextMenuGuard, requireRoot } from "@src/ui/dom";

// 挂载工作区主窗界面并接入插件状态推送。
function mountWorkspacePage(client: HostClient, root: HTMLElement, workspaceId: string): void {
  const { api, transport } = client;
  let plugins: PluginView[] = [];
  let currentPluginId: string | null = null;
  let notice: string | null = null;
  const frames = new Map<string, HTMLIFrameElement>();
  const keepalive = new DockKeepalive();

  root.className = "flex h-screen w-screen overflow-hidden bg-slate-50 text-sm text-slate-900";
  clearElement(root);

  const dock = createElement(
    "aside",
    "flex w-20 shrink-0 flex-col items-center gap-2 overflow-y-auto border-r border-slate-200 bg-white p-2",
  );
  const main = createElement("main", "flex min-w-0 flex-1 flex-col");
  const header = createElement(
    "header",
    "flex h-11 shrink-0 items-center justify-between border-b border-slate-200 bg-white px-3",
  );
  const headerTitle = createElement("span", "truncate text-xs font-medium text-slate-700", "CogX");
  const closeButton = createElement(
    "button",
    "hidden rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-rose-400 hover:text-rose-600",
    "关闭插件",
  );
  header.appendChild(headerTitle);
  header.appendChild(closeButton);
  const noticeBox = createElement(
    "div",
    "hidden shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1 text-[11px] text-amber-700",
  );
  const viewport = createElement("div", "relative min-h-0 flex-1 bg-white");
  main.appendChild(header);
  main.appendChild(noticeBox);
  main.appendChild(viewport);
  root.appendChild(dock);
  root.appendChild(main);

  function setNotice(message: string | null): void {
    notice = message;
    if (message === null || message.length === 0) {
      noticeBox.className = "hidden shrink-0 border-b border-amber-300 px-3 py-1";
      noticeBox.textContent = "";
      return;
    }
    noticeBox.className =
      "shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1 text-[11px] text-amber-700";
    noticeBox.textContent = notice;
  }

  function dockPlugins(): PluginView[] {
    const result: PluginView[] = [];
    for (const plugin of plugins) {
      if (
        plugin.installed &&
        plugin.favorited &&
        plugin.enabled &&
        plugin.default_mode === "dock"
      ) {
        result.push(plugin);
      }
    }
    return result;
  }

  function findPlugin(pluginId: string | null): PluginView | null {
    if (pluginId === null) {
      return null;
    }
    for (const plugin of dockPlugins()) {
      if (plugin.plugin_id === pluginId) {
        return plugin;
      }
    }
    return null;
  }

  function removeFrame(): void {
    if (frame !== null) {
      frame.remove();
      frame = null;
    }
  }

  function mountFrame(plugin: PluginView): void {
    removeFrame();
    const nextFrame = document.createElement("iframe");
    nextFrame.className = "h-full w-full border-0 bg-white";
    nextFrame.title = plugin.title;
    nextFrame.src = `http://${plugin.domain}:${window.location.port}/`;
    viewport.appendChild(nextFrame);
    frame = nextFrame;
  }

  function renderEmpty(): void {
    const existing = viewport.querySelector("[data-empty-home]");
    const hasFrame = frame !== null;
    if (hasFrame) {
      if (existing !== null) {
        existing.remove();
      }
      return;
    }
    if (existing !== null) {
      return;
    }
    const empty = createElement(
      "div",
      "flex h-full flex-col items-center justify-center gap-3 p-6 text-center",
    );
    empty.setAttribute("data-empty-home", "true");
    empty.appendChild(
      createElement("h2", "text-base font-semibold text-slate-800", "还没有打开的插件"),
    );
    empty.appendChild(
      createElement(
        "p",
        "max-w-md text-xs text-slate-500",
        "在左侧 Dock 栏点击已启用的插件图标即可打开；插件的收藏与启停在 CogX 控制中心管理。",
      ),
    );
    viewport.appendChild(empty);
  }

  function renderDock(): void {
    clearElement(dock);
    for (const plugin of dockPlugins()) {
      const active = plugin.plugin_id === currentPluginId;
      const button = createElement(
        "button",
        active
          ? "flex h-14 w-14 shrink-0 items-center justify-center rounded-lg border border-sky-400 bg-sky-50 text-lg text-slate-800"
          : "flex h-14 w-14 shrink-0 items-center justify-center rounded-lg border border-slate-200 bg-white text-lg text-slate-700 hover:border-sky-400",
      );
      button.title = plugin.title;
      button.setAttribute("aria-label", plugin.title);
      appendDockIcon(button, plugin);
      button.addEventListener("click", () => {
        void openPlugin(plugin);
      });
      dock.appendChild(button);
    }
  }

  function appendDockIcon(button: HTMLButtonElement, plugin: PluginView): void {
    const fallback = plugin.title.trim().length > 0 ? plugin.title.trim().charAt(0) : "?";
    const fallbackNode = createElement("span", "text-base font-semibold", fallback);
    if (plugin.icon === null || plugin.icon.length === 0) {
      button.appendChild(fallbackNode);
      return;
    }
    let relative = plugin.icon;
    while (relative.startsWith("./")) {
      relative = relative.slice(2);
    }
    if (relative.length === 0) {
      button.appendChild(fallbackNode);
      return;
    }
    const image = document.createElement("img");
    image.className = "h-8 w-8 rounded object-cover";
    image.alt = plugin.title;
    image.src = `http://${plugin.domain}:${window.location.port}/${relative}`;
    image.addEventListener("error", () => {
      image.remove();
      button.appendChild(fallbackNode);
    });
    button.appendChild(image);
  }

  function renderChrome(): void {
    const current = findPlugin(currentPluginId);
    if (current === null) {
      headerTitle.textContent = "CogX";
      closeButton.className = "hidden";
    } else {
      headerTitle.textContent = current.title;
      closeButton.className =
        "rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-rose-400 hover:text-rose-600";
    }
    renderDock();
    renderEmpty();
  }

  async function openPlugin(plugin: PluginView): Promise<void> {
    setNotice(null);
    try {
      const updated = await api.openPlugin(workspaceId, plugin.plugin_id);
      if (currentPluginId === updated.plugin_id && frame !== null) {
        renderChrome();
        return;
      }
      currentPluginId = updated.plugin_id;
      mountFrame(updated);
      renderChrome();
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function closeCurrent(): Promise<void> {
    if (currentPluginId === null) {
      return;
    }
    const pluginId = currentPluginId;
    setNotice(null);
    try {
      await api.closePlugin(workspaceId, pluginId);
      currentPluginId = null;
      removeFrame();
      renderChrome();
      await refreshPlugins();
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshPlugins(): Promise<void> {
    try {
      plugins = await api.listPlugins(workspaceId);
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    if (findPlugin(currentPluginId) === null) {
      currentPluginId = null;
      removeFrame();
    }
    if (currentPluginId === null) {
      for (const plugin of dockPlugins()) {
        if (plugin.running) {
          currentPluginId = plugin.plugin_id;
          mountFrame(plugin);
          break;
        }
      }
    }
    renderChrome();
  }

  closeButton.addEventListener("click", () => {
    void closeCurrent();
  });

  api.onPush((event: string, data: JsonValue) => {
    if (event !== "plugins-changed") {
      return;
    }
    let changedWorkspace: string | null = null;
    if (typeof data === "object" && data !== null && !Array.isArray(data)) {
      const value = data["workspace_id"];
      if (typeof value === "string") {
        changedWorkspace = value;
      }
    }
    if (changedWorkspace === null || changedWorkspace === workspaceId) {
      void refreshPlugins();
    }
  });

  transport.addOnOpen(() => {
    void refreshPlugins();
  });

  renderChrome();
}

// 入口：校验工作区参数并挂载主窗。
function boot(): void {
  installContextMenuGuard();
  const root = requireRoot();
  const params = new URLSearchParams(window.location.search);
  const workspaceId = params.get("workspace") ?? "";
  if (workspaceId.length === 0) {
    root.textContent = "缺少工作区参数，无法打开主窗。";
    return;
  }
  const client = createHostClient();
  if (client === null) {
    root.textContent = "CogX 工作区初始化失败：缺少宿主引导数据。";
    return;
  }
  installDevtoolsButton(client.api, `workspace-${workspaceId}`);
  mountWorkspacePage(client, root, workspaceId);
}

try {
  boot();
} catch (error) {
  const root = document.getElementById("app");
  if (root !== null) {
    root.textContent = `CogX 工作区启动失败：${errorMessage(error)}`;
  }
  console.error("[cogx] workspace boot failed", error);
}
