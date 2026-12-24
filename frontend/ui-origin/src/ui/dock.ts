// 共享程序坞渲染：主窗内嵌与独立 dock.html 共用，支持图标、激活态与拖拽排序。

import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import { buildDockEntries, buildDockItemsAfterReorder } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { createElement } from "@src/ui/dom";
import { hashPluginIconColor, textIconInitial } from "@src/ui/icon";

/// 程序坞渲染参数与交互回调。
export interface DockRenderOptions {
  plugins: PluginViewModel[];
  presets: PresetView[];
  dock: DockConfig;
  activePluginId: string | null;
  activePresetId: string | null;
  onSelectPlugin(plugin: PluginViewModel): void;
  onSelectPreset(preset: PresetView): void;
  onReorder(items: DockItem[]): void;
  /// 独立 Dock 窗开启：内容超出一屏时末尾显示“更多”与完整入口列表。
  overflowMore?: boolean;
}

const BUTTON_BASE =
  "relative flex h-14 w-14 shrink-0 items-center justify-center overflow-hidden rounded-xl text-lg font-semibold transition-colors";
const BUTTON_IDLE = `${BUTTON_BASE} border border-slate-200 bg-white shadow-sm hover:border-sky-400`;
const BUTTON_ACTIVE = `${BUTTON_BASE} border-2 border-sky-500 bg-white shadow-md`;

/// 渲染程序坞到指定容器；容器自身需已具备尺寸与布局样式。
export function renderDock(container: HTMLElement, options: DockRenderOptions): void {
  const entries = buildDockEntries(
    options.plugins,
    options.presets,
    options.dock.items,
    options.dock.hidden,
  );
  container.textContent = "";
  // 清理上一次渲染遗留的“更多”浮层，避免入口列表重复叠在页面上。
  const stalePanels = document.querySelectorAll("[data-dock-more-panel]");
  for (const panel of Array.from(stalePanels)) {
    panel.remove();
  }
  let draggedKey: string | null = null;
  for (const entry of entries) {
    const active =
      (entry.kind === "plugin" && entry.id === options.activePluginId) ||
      (entry.kind === "preset" && entry.id === options.activePresetId);
    const button = createElement("button", active ? BUTTON_ACTIVE : BUTTON_IDLE);
    button.type = "button";
    button.title = entry.title;
    button.draggable = true;
    button.dataset["dockKey"] = entry.key;
    const colorKey = entry.kind === "plugin" ? entry.plugin.plugin_id : entry.key;
    const color = hashPluginIconColor(colorKey);
    button.style.backgroundColor = color;
    if (entry.kind === "plugin") {
      appendPluginIcon(button, entry.plugin);
      if (entry.plugin.running) {
        appendRunningDot(button);
      }
      button.addEventListener("click", () => {
        options.onSelectPlugin(entry.plugin);
      });
    } else {
      button.appendChild(
        createElement("span", "text-base font-semibold text-white", textIconInitial(entry.title)),
      );
      if (entry.preset.running) {
        appendRunningDot(button);
      }
      button.addEventListener("click", () => {
        options.onSelectPreset(entry.preset);
      });
    }
    if (active) {
      button.appendChild(
        createElement(
          "span",
          "absolute left-0 top-1/2 h-8 w-1 -translate-y-1/2 rounded-r bg-white/90",
        ),
      );
    }
    button.addEventListener("dragstart", (event) => {
      draggedKey = entry.key;
      event.dataTransfer?.setData("text/plain", entry.key);
      if (event.dataTransfer !== null) {
        event.dataTransfer.effectAllowed = "move";
      }
    });
    button.addEventListener("dragover", (event) => {
      event.preventDefault();
    });
    button.addEventListener("drop", (event) => {
      event.preventDefault();
      const sourceKey = draggedKey ?? event.dataTransfer?.getData("text/plain") ?? null;
      if (sourceKey === null || sourceKey === entry.key) {
        return;
      }
      const fromIndex = entries.findIndex((item) => item.key === sourceKey);
      const toIndex = entries.findIndex((item) => item.key === entry.key);
      if (fromIndex < 0 || toIndex < 0) {
        return;
      }
      const next = entries.slice();
      const moved = next.splice(fromIndex, 1)[0];
      if (moved === undefined) {
        return;
      }
      next.splice(toIndex, 0, moved);
      options.onReorder(buildDockItemsAfterReorder(next, options.dock.items));
    });
    container.appendChild(button);
  }
  if (entries.length === 0) {
    container.appendChild(
      createElement(
        "p",
        "px-2 text-center text-[10px] leading-snug text-slate-400",
        t("dockUi.empty"),
      ),
    );
  }
  if (options.overflowMore === true && entries.length > 0 && isOverflowing(container)) {
    appendMoreButton(container, entries, options);
  }
}

// 判断容器内容是否超出可视高度；未布局（测试或无尺寸环境）时返回 false。
function isOverflowing(container: HTMLElement): boolean {
  if (container.clientHeight <= 0) {
    return false;
  }
  return container.scrollHeight > container.clientHeight + 1;
}

// 独立 Dock 窗末尾的“更多”按钮：点开完整入口列表浮层。
function appendMoreButton(
  container: HTMLElement,
  entries: DockEntry[],
  options: DockRenderOptions,
): void {
  const moreButton = createElement(
    "button",
    "sticky bottom-0 z-10 mt-1 flex h-10 w-14 shrink-0 items-center justify-center rounded-xl border border-slate-300 bg-white text-[11px] font-medium text-slate-700 shadow-sm hover:border-sky-400",
    t("dockUi.more"),
  ) as HTMLButtonElement;
  moreButton.type = "button";
  let panel: HTMLElement | null = null;

  function closePanel(): void {
    if (panel !== null) {
      panel.remove();
      panel = null;
    }
  }

  function openPanel(): void {
    closePanel();
    const overlay = createElement(
      "div",
      "fixed inset-0 z-50 flex items-start justify-end bg-slate-900/20 p-2",
    );
    overlay.dataset["dockMorePanel"] = "true";
    const list = createElement(
      "div",
      "flex max-h-full w-56 flex-col gap-1 overflow-y-auto rounded-lg border border-slate-200 bg-white p-2 shadow-xl",
    );
    const header = createElement("div", "flex items-center justify-between gap-2 px-1 pb-1");
    header.appendChild(
      createElement("span", "text-xs font-medium text-slate-700", t("dockUi.allPlugins")),
    );
    const close = createElement(
      "button",
      "rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-600 hover:border-sky-400",
      t("dockUi.close"),
    ) as HTMLButtonElement;
    close.type = "button";
    close.addEventListener("click", closePanel);
    header.appendChild(close);
    list.appendChild(header);
    for (const entry of entries) {
      const item = createElement(
        "button",
        "flex items-center gap-2 rounded px-2 py-1.5 text-left text-xs text-slate-700 hover:bg-slate-100",
      ) as HTMLButtonElement;
      item.type = "button";
      item.title = entry.title;
      const badge = createElement(
        "span",
        "flex h-6 w-6 shrink-0 items-center justify-center rounded text-[11px] font-semibold text-white",
        textIconInitial(entry.title),
      );
      const badgeKey = entry.kind === "plugin" ? entry.plugin.plugin_id : entry.key;
      badge.style.backgroundColor = hashPluginIconColor(badgeKey);
      item.appendChild(badge);
      item.appendChild(createElement("span", "truncate", entry.title));
      item.addEventListener("click", () => {
        closePanel();
        if (entry.kind === "plugin") {
          options.onSelectPlugin(entry.plugin);
        } else {
          options.onSelectPreset(entry.preset);
        }
      });
      list.appendChild(item);
    }
    overlay.appendChild(list);
    overlay.addEventListener("click", (event) => {
      if (event.target === overlay) {
        closePanel();
      }
    });
    document.body.appendChild(overlay);
    panel = overlay;
  }

  moreButton.addEventListener("click", () => {
    if (panel === null) {
      openPanel();
    } else {
      closePanel();
    }
  });
  container.appendChild(moreButton);
}

// 插件有可用图标时优先显示图标，否则退回首字文字图标。
function appendPluginIcon(button: HTMLButtonElement, plugin: PluginViewModel): void {
  const fallback = createElement(
    "span",
    "text-base font-semibold text-white",
    textIconInitial(plugin.title),
  );
  if (plugin.icon === null || plugin.icon.length === 0) {
    button.appendChild(fallback);
    return;
  }
  let relative = plugin.icon;
  while (relative.startsWith("./")) {
    relative = relative.slice(2);
  }
  if (relative.length === 0) {
    button.appendChild(fallback);
    return;
  }
  const image = document.createElement("img");
  image.className = "h-9 w-9 rounded-lg object-cover";
  image.alt = plugin.title;
  image.src = `http://${plugin.domain}:${window.location.port}/${relative}`;
  image.addEventListener("error", () => {
    image.remove();
    button.appendChild(fallback);
  });
  button.appendChild(image);
}

// 运行中的入口右下角显示小圆点。
function appendRunningDot(button: HTMLButtonElement): void {
  button.appendChild(
    createElement(
      "span",
      "absolute bottom-1 right-1 h-2 w-2 rounded-full bg-emerald-500 ring-2 ring-white",
    ),
  );
}
