// 导航栏控制器：plugin-api 固定结构与行为，主题只提供 Shadow DOM 内的追加样式。
// 一般插件与 Weblet 共用同一套接口，样式到达方式差异在内部消化。

import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import { NAVBAR_BASE_CSS } from "@src/navbar/base-css";
import { NAVBAR_TEMPLATE } from "@src/navbar/template";

const ADDRESS_MAX_LENGTH = 48;
const COPY_FEEDBACK_MS = 1500;
const MAX_HISTORY_ENTRIES = 50;

/// 导航栏控制器：由 app 装配层创建，接收宿主推送的开关与主题样式。
export interface NavbarController {
  /// 更新开关；禁用时卸载 Shadow DOM，启用时挂载。
  setEnabled(enabled: boolean): void;
  /// 更新主题 navbar CSS；null 或空串只保留内置基础样式。
  setThemeCss(css: string | null): void;
  /// 彻底销毁控制器与挂载的节点。
  destroy(): void;
}

/// 创建导航栏控制器；非顶层页面不挂载任何节点。
export function createNavbarController(options: {
  bootstrap: PluginBootstrap;
  isTop: boolean;
  initialThemeCss?: string;
}): NavbarController {
  const { bootstrap, isTop } = options;
  let enabled = bootstrap.navbar_enabled === true;
  let themeCss = options.initialThemeCss ?? "";
  let host: HTMLElement | null = null;
  let themeStyle: HTMLStyleElement | null = null;
  let cleanup: (() => void) | null = null;
  let destroyed = false;

  function mount(): void {
    if (!isTop || destroyed || host !== null) {
      return;
    }
    const body = document.body;
    if (body === null) {
      return;
    }
    host = document.createElement("div");
    host.setAttribute("data-cogx-navbar-host", "");
    const shadow = host.attachShadow({ mode: "open" });
    const baseStyle = document.createElement("style");
    baseStyle.setAttribute("data-cogx-navbar-base", "");
    baseStyle.textContent = NAVBAR_BASE_CSS;
    shadow.appendChild(baseStyle);
    themeStyle = document.createElement("style");
    themeStyle.setAttribute("data-cogx-navbar-theme", "");
    themeStyle.textContent = themeCss;
    shadow.appendChild(themeStyle);
    shadow.appendChild(document.createRange().createContextualFragment(NAVBAR_TEMPLATE));
    body.appendChild(host);
    cleanup = bindNavbar(shadow, bootstrap);
  }

  function unmount(): void {
    if (cleanup !== null) {
      try {
        cleanup();
      } catch (error) {
        console.error("[cogx] navbar cleanup failed", error);
      }
      cleanup = null;
    }
    if (host !== null) {
      host.remove();
      host = null;
    }
    themeStyle = null;
  }

  function ensureMountedWhenReady(): void {
    if (!enabled || host !== null) {
      return;
    }
    if (typeof document === "undefined") {
      return;
    }
    if (document.body !== null) {
      mount();
      return;
    }
    document.addEventListener(
      "DOMContentLoaded",
      () => {
        if (enabled && !destroyed) {
          mount();
        }
      },
      { once: true },
    );
  }

  function setEnabled(next: boolean): void {
    enabled = next;
    if (!isTop || destroyed) {
      return;
    }
    if (!enabled) {
      unmount();
      return;
    }
    ensureMountedWhenReady();
  }

  function setThemeCss(css: string | null): void {
    themeCss = css ?? "";
    if (themeStyle !== null) {
      themeStyle.textContent = themeCss;
    }
  }

  function destroy(): void {
    destroyed = true;
    enabled = false;
    unmount();
  }

  if (enabled) {
    ensureMountedWhenReady();
  }

  return { setEnabled, setThemeCss, destroy };
}

// 在 ShadowRoot 内绑定按钮、历史栈与折叠状态；返回清理函数。
function bindNavbar(shadow: ShadowRoot, bootstrap: PluginBootstrap): (() => void) | null {
  const root = shadow.querySelector<HTMLElement>("[data-cogx-navbar]");
  if (root === null) {
    return null;
  }
  const capsule = root.querySelector<HTMLElement>("[data-cogx-navbar-capsule]");
  const backButton = root.querySelector<HTMLButtonElement>('[data-cogx-navbar-action="back"]');
  const forwardButton = root.querySelector<HTMLButtonElement>(
    '[data-cogx-navbar-action="forward"]',
  );
  const reloadButton = root.querySelector<HTMLButtonElement>('[data-cogx-navbar-action="reload"]');
  const homeButton = root.querySelector<HTMLButtonElement>('[data-cogx-navbar-action="home"]');
  const collapseButton = root.querySelector<HTMLButtonElement>(
    '[data-cogx-navbar-action="collapse"]',
  );
  const addressRow = root.querySelector<HTMLElement>("[data-cogx-navbar-address-row]");
  const addressText = root.querySelector<HTMLElement>("[data-cogx-navbar-address]");
  const copyButton = root.querySelector<HTMLButtonElement>('[data-cogx-navbar-action="copy"]');
  const ball = root.querySelector<HTMLButtonElement>('[data-cogx-navbar-action="expand"]');
  if (
    capsule === null ||
    backButton === null ||
    forwardButton === null ||
    reloadButton === null ||
    homeButton === null ||
    collapseButton === null
  ) {
    return null;
  }
  const pluginId = bootstrap.instance.plugin_id;
  const weblet = bootstrap.meta.weblet;
  const isWeblet = weblet !== null;
  const homeUrl = isWeblet ? weblet.url : `${window.location.origin}/`;

  let destroyed = false;
  let copyResetTimer: number | null = null;
  let addressVisible = window.location.href;

  let storage: Storage | null = null;
  try {
    storage = window.sessionStorage ?? null;
  } catch {
    storage = null;
  }
  const historyKey = `cogx.navbar.history:${pluginId}`;
  const collapsedKey = `cogx.navbar.collapsed:${pluginId}`;
  let entries: string[] = [window.location.href];
  let index = 0;

  function saveHistory(): void {
    if (storage === null) {
      return;
    }
    try {
      storage.setItem(historyKey, JSON.stringify({ entries, index }));
    } catch {
      // 存储被禁用时只保留当前文档会话内的跟踪。
    }
  }

  if (storage !== null) {
    try {
      const raw = storage.getItem(historyKey);
      if (raw !== null) {
        const parsed = JSON.parse(raw) as { entries?: unknown; index?: unknown };
        if (Array.isArray(parsed.entries) && typeof parsed.index === "number") {
          const parsedEntries = parsed.entries.filter(
            (item): item is string => typeof item === "string",
          );
          if (parsedEntries.length > 0) {
            entries = parsedEntries;
            index = Math.max(0, Math.min(Math.trunc(parsed.index), entries.length - 1));
          }
        }
      }
    } catch {
      entries = [window.location.href];
      index = 0;
    }
  }

  function trimHistory(): void {
    if (entries.length <= MAX_HISTORY_ENTRIES) {
      return;
    }
    const drop = entries.length - MAX_HISTORY_ENTRIES;
    entries = entries.slice(drop);
    index = Math.max(0, index - drop);
  }

  function resetHistory(url: string): void {
    entries = [url];
    index = 0;
    saveHistory();
  }

  function readNavigationType(): string {
    try {
      const records = window.performance.getEntriesByType("navigation");
      const first = records[0] as PerformanceNavigationTiming | undefined;
      return typeof first?.type === "string" ? first.type : "navigate";
    } catch {
      return "navigate";
    }
  }

  const initialUrl = window.location.href;
  const navigationType = readNavigationType();
  if (navigationType === "reload") {
    if (entries[index] !== initialUrl) {
      entries = entries.slice(0, index);
      entries.push(initialUrl);
    }
  } else if (navigationType === "back_forward") {
    if (index > 0 && entries[index - 1] === initialUrl) {
      index -= 1;
    } else if (index + 1 < entries.length && entries[index + 1] === initialUrl) {
      index += 1;
    } else {
      resetHistory(initialUrl);
    }
  } else if (!(entries.length === 1 && entries[0] === initialUrl)) {
    if (entries[index] !== initialUrl) {
      entries = entries.slice(0, index + 1);
      entries.push(initialUrl);
      index = entries.length - 1;
    }
  }
  trimHistory();
  saveHistory();

  function truncateMiddle(text: string, maxLength: number): string {
    const characters = Array.from(text);
    if (characters.length <= maxLength) {
      return text;
    }
    if (maxLength <= 1) {
      return "…";
    }
    const keep = maxLength - 1;
    const headLength = Math.ceil(keep / 2);
    const tailLength = keep - headLength;
    const head = characters.slice(0, headLength).join("");
    const tail = tailLength > 0 ? characters.slice(characters.length - tailLength).join("") : "";
    return `${head}…${tail}`;
  }

  function refreshControls(): void {
    if (backButton === null || forwardButton === null) {
      return;
    }
    backButton.disabled = index <= 0;
    forwardButton.disabled = index + 1 >= entries.length;
    if (isWeblet && addressRow !== null && addressText !== null) {
      addressRow.hidden = false;
      addressVisible = window.location.href;
      addressText.textContent = truncateMiddle(addressVisible, ADDRESS_MAX_LENGTH);
      addressText.title = addressVisible;
    }
  }

  function applyCollapsed(collapsed: boolean): void {
    if (capsule === null) {
      return;
    }
    capsule.hidden = collapsed;
    if (ball !== null) {
      ball.hidden = !collapsed;
    }
    if (storage !== null) {
      try {
        storage.setItem(collapsedKey, collapsed ? "1" : "0");
      } catch {
        // 存储不可用时只影响会话恢复。
      }
    }
  }

  let initiallyCollapsed = false;
  if (storage !== null) {
    try {
      initiallyCollapsed = storage.getItem(collapsedKey) === "1";
    } catch {
      initiallyCollapsed = false;
    }
  }
  applyCollapsed(initiallyCollapsed);
  refreshControls();

  function onHistoryPush(url: string): void {
    entries = entries.slice(0, index + 1);
    entries.push(url);
    index = entries.length - 1;
    trimHistory();
    saveHistory();
  }

  function onHistoryReplace(url: string): void {
    entries[index] = url;
    saveHistory();
  }

  function onHistoryPop(url: string): void {
    if (index > 0 && entries[index - 1] === url) {
      index -= 1;
    } else if (index + 1 < entries.length && entries[index + 1] === url) {
      index += 1;
    } else if (entries[index] !== url) {
      entries = entries.slice(0, index + 1);
      entries.push(url);
      index = entries.length - 1;
    }
    trimHistory();
    saveHistory();
  }

  function copyToClipboard(text: string): Promise<boolean> {
    try {
      const clipboard = window.navigator.clipboard;
      if (!clipboard || typeof clipboard.writeText !== "function") {
        return Promise.resolve(false);
      }
      return clipboard.writeText(text).then(
        () => true,
        () => false,
      );
    } catch {
      return Promise.resolve(false);
    }
  }

  const onClickBack = (): void => {
    if (index > 0) {
      window.history.back();
    }
  };
  const onClickForward = (): void => {
    if (index + 1 < entries.length) {
      window.history.forward();
    }
  };
  const onClickReload = (): void => {
    window.location.reload();
  };
  const onClickHome = (): void => {
    window.location.assign(homeUrl);
  };
  const onClickCollapse = (): void => {
    applyCollapsed(true);
  };
  const onClickExpand = (): void => {
    applyCollapsed(false);
  };
  const onClickCopy = (): void => {
    if (!isWeblet || copyButton === null || copyButton.disabled) {
      return;
    }
    void copyToClipboard(addressVisible).then((copied) => {
      if (!copied || destroyed) {
        return;
      }
      copyButton.classList.add("copied");
      copyButton.disabled = true;
      if (copyResetTimer !== null) {
        window.clearTimeout(copyResetTimer);
      }
      copyResetTimer = window.setTimeout(() => {
        copyResetTimer = null;
        if (!destroyed) {
          copyButton.classList.remove("copied");
          copyButton.disabled = false;
        }
      }, COPY_FEEDBACK_MS);
    });
  };

  backButton.addEventListener("click", onClickBack);
  forwardButton.addEventListener("click", onClickForward);
  reloadButton.addEventListener("click", onClickReload);
  homeButton.addEventListener("click", onClickHome);
  collapseButton.addEventListener("click", onClickCollapse);
  ball?.addEventListener("click", onClickExpand);
  copyButton?.addEventListener("click", onClickCopy);

  const originalPushState = window.history.pushState;
  const originalReplaceState = window.history.replaceState;
  window.history.pushState = function (data, unused, url) {
    originalPushState.call(window.history, data, unused, url);
    onHistoryPush(window.location.href);
    refreshControls();
  };
  window.history.replaceState = function (data, unused, url) {
    originalReplaceState.call(window.history, data, unused, url);
    onHistoryReplace(window.location.href);
    refreshControls();
  };
  const onPopState = (): void => {
    onHistoryPop(window.location.href);
    refreshControls();
  };
  window.addEventListener("popstate", onPopState);

  return () => {
    destroyed = true;
    if (copyResetTimer !== null) {
      window.clearTimeout(copyResetTimer);
      copyResetTimer = null;
    }
    backButton.removeEventListener("click", onClickBack);
    forwardButton.removeEventListener("click", onClickForward);
    reloadButton.removeEventListener("click", onClickReload);
    homeButton.removeEventListener("click", onClickHome);
    collapseButton.removeEventListener("click", onClickCollapse);
    ball?.removeEventListener("click", onClickExpand);
    copyButton?.removeEventListener("click", onClickCopy);
    window.removeEventListener("popstate", onPopState);
    window.history.pushState = originalPushState;
    window.history.replaceState = originalReplaceState;
  };
}

/// 解析 `_cogx_inject` 帧里 `navbar-theme` 样式包，提交时回调合并后的 CSS，卸载时回调 null。
export function createNavbarThemeReceiver(
  onCss: (css: string | null) => void,
): (frame: { event: string; data: unknown }, payload: ArrayBuffer | null) => void {
  let staged: string[] | null = null;
  return (frame, payload) => {
    if (frame.event !== "_cogx_inject") {
      return;
    }
    const data = frame.data;
    if (typeof data !== "object" || data === null) {
      return;
    }
    const record = data as Record<string, unknown>;
    if (record["id"] !== "navbar-theme") {
      return;
    }
    const action = record["action"];
    if (action === "begin") {
      staged = [];
      return;
    }
    if (action === "file") {
      if (staged === null || record["role"] !== "style") {
        return;
      }
      const bytes = payload === null ? new Uint8Array(0) : new Uint8Array(payload);
      staged.push(new TextDecoder().decode(bytes));
      return;
    }
    if (action === "commit") {
      const css = staged === null ? "" : staged.join("\n");
      staged = null;
      onCss(css);
      return;
    }
    if (action === "unmount") {
      staged = null;
      onCss(null);
    }
  };
}
