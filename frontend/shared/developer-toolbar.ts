// 开发者工具栏：宿主提供的 Shadow DOM 悬浮工具条，仅开发者模式开启时显示。
// 默认收起；鼠标悬停时展开成维修黄胶囊，提供刷新与打开开发者工具两个动作。

/// 开发者工具栏按钮提示文案（无可见文字，仅 title / aria-label）。
export interface DeveloperToolbarLabels {
  /// 刷新按钮提示文案。
  refresh: string;
  /// 打开开发者工具按钮提示文案。
  devtools: string;
  /// 主按钮提示文案。
  toggle: string;
}

/// 开发者工具栏创建选项。
export interface DeveloperToolbarOptions {
  /// 按钮提示文案。
  labels: DeveloperToolbarLabels;
  /// 打开开发者工具回调。
  onOpenDevtools: () => void | Promise<void>;
  /// 刷新回调；缺省整页刷新。
  onRefresh?: () => void;
}

/// 开发者工具栏控制器。
export interface DeveloperToolbar {
  /// 显示或隐藏工具栏；关闭后移除 DOM 与事件监听。
  setEnabled(enabled: boolean): void;
  /// 移除 DOM 与事件监听。
  dispose(): void;
}

// 工具条内联图标：刷新、代码块、工具（扳手）。
const ICON_REFRESH =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>';
const ICON_CODE =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>';
const ICON_TOOL =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/></svg>';

// 维修工黄：高饱和警示黄，配柔和外阴影形成悬浮胶囊。
const REPAIR_YELLOW = "#f2c200";

// 工具条样式：纵向胶囊、阴影常驻；扳手只是视觉标识，不可点击也不做 hover。
const TOOLBAR_STYLE = `
.toolbar {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border-radius: 9999px;
  background: ${REPAIR_YELLOW};
  box-shadow:
    0 6px 20px rgba(0, 0, 0, 0.32),
    0 0 0 1px rgba(0, 0, 0, 0.14);
  pointer-events: auto;
  transition: padding 140ms ease;
}
.toolbar[data-expanded="true"] { padding: 3px; }
.actions {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  max-height: 0;
  opacity: 0;
  overflow: hidden;
  transition: max-height 180ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 130ms ease;
}
.toolbar[data-expanded="true"] .actions { max-height: 56px; opacity: 1; }
.action {
  pointer-events: auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 9999px;
  background: transparent;
  color: #1a1a1a;
  cursor: pointer;
  transition: transform 160ms ease, opacity 160ms ease, filter 160ms ease;
}
.action:hover { transform: scale(1.1); opacity: 0.88; filter: drop-shadow(0 3px 8px rgba(0, 0, 0, 0.28)); }
.toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  color: #1a1a1a;
  pointer-events: none;
}
svg { width: 13px; height: 13px; display: block; }
`;

// 创建开发者工具栏控制器：构造时不触碰 DOM，首次启用时才挂载。
export function createDeveloperToolbar(options: DeveloperToolbarOptions): DeveloperToolbar {
  let host: HTMLDivElement | null = null;
  let shadow: ShadowRoot | null = null;
  let enabled = false;
  let expanded = false;

  // 更新展开状态：同步胶囊的 data-expanded 与主按钮 aria-expanded。
  function setExpanded(next: boolean): void {
    expanded = next;
    if (shadow === null) {
      return;
    }
    const toolbar = shadow.querySelector<HTMLElement>("[data-toolbar]");
    if (toolbar !== null) {
      toolbar.setAttribute("data-expanded", String(expanded));
    }
  }

  // 点击工具条外部时收起。
  function handlePointerDown(event: Event): void {
    if (host === null || expanded === false) {
      return;
    }
    if (!event.composedPath().includes(host)) {
      setExpanded(false);
    }
  }

  // 执行刷新动作并收起工具栏。
  function handleRefresh(): void {
    setExpanded(false);
    if (options.onRefresh !== undefined) {
      options.onRefresh();
      return;
    }
    window.location.reload();
  }

  // 执行打开开发者工具动作并收起工具栏。
  function handleOpenDevtools(): void {
    setExpanded(false);
    try {
      const result = options.onOpenDevtools();
      if (result instanceof Promise) {
        result.catch(() => {});
      }
    } catch {
      // 打开失败由调用方记录，不影响页面。
    }
  }

  // 挂载 Shadow DOM 工具条：宿主节点用内联 !important 固定位置，避免被页面样式覆盖。
  function mount(): void {
    if (host !== null || typeof document === "undefined") {
      return;
    }
    const element = document.createElement("div");
    element.setAttribute("data-cogx-developer-toolbar", "");
    const style = element.style;
    style.setProperty("all", "initial", "important");
    style.setProperty("position", "fixed", "important");
    style.setProperty("right", "8px", "important");
    style.setProperty("bottom", "8px", "important");
    style.setProperty("z-index", "2147483647", "important");
    style.setProperty("display", "block", "important");
    style.setProperty("pointer-events", "none", "important");
    const root = element.attachShadow({ mode: "closed" });
    root.innerHTML = `<style>${TOOLBAR_STYLE}</style>
      <div class="toolbar" data-toolbar data-expanded="false">
        <div class="actions" data-actions>
          <button type="button" class="action" data-action="refresh">${ICON_REFRESH}</button>
          <button type="button" class="action" data-action="devtools">${ICON_CODE}</button>
        </div>
        <span class="toggle" data-toggle aria-hidden="true">${ICON_TOOL}</span>
      </div>`;
    const toolbar = root.querySelector<HTMLElement>("[data-toolbar]");
    const refreshButton = root.querySelector<HTMLButtonElement>('[data-action="refresh"]');
    const devtoolsButton = root.querySelector<HTMLButtonElement>('[data-action="devtools"]');
    const toggle = root.querySelector<HTMLElement>("[data-toggle]");
    if (toolbar === null || refreshButton === null || devtoolsButton === null || toggle === null) {
      return;
    }
    refreshButton.title = options.labels.refresh;
    refreshButton.setAttribute("aria-label", options.labels.refresh);
    devtoolsButton.title = options.labels.devtools;
    devtoolsButton.setAttribute("aria-label", options.labels.devtools);
    toolbar.title = options.labels.toggle;
    toolbar.addEventListener("mouseenter", () => setExpanded(true));
    toolbar.addEventListener("mouseleave", () => setExpanded(false));
    refreshButton.addEventListener("click", handleRefresh);
    devtoolsButton.addEventListener("click", handleOpenDevtools);
    // 脚本在文档开头注入时 body 可能尚未创建，先挂到 documentElement。
    const container = document.body ?? document.documentElement;
    container.appendChild(element);
    document.addEventListener("pointerdown", handlePointerDown, true);
    host = element;
    shadow = root;
    setExpanded(false);
  }

  // 卸载工具条并清理事件监听。
  function unmount(): void {
    if (host === null) {
      return;
    }
    document.removeEventListener("pointerdown", handlePointerDown, true);
    host.remove();
    host = null;
    shadow = null;
    expanded = false;
  }

  function setEnabled(next: boolean): void {
    if (next === enabled) {
      return;
    }
    enabled = next;
    if (enabled) {
      mount();
    } else {
      unmount();
    }
  }

  return {
    setEnabled,
    dispose(): void {
      unmount();
      enabled = false;
    },
  };
}
