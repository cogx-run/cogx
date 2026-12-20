// 共享程序坞渲染：主窗内嵌与独立 dock.html 共用，支持图标、激活态与拖拽排序。

import type { DockConfig } from "@shared/types/DockConfig";
import type { DockItem } from "@shared/types/DockItem";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetView } from "@shared/types/PresetView";
import { t } from "@src/i18n";
import { buildDockEntries, buildDockItemsAfterReorder } from "@src/ui/dock-model";
import { createElement } from "@src/ui/dom";
import { hashTextIconColor, textIconInitial } from "@src/ui/icon";

/// 程序坞渲染参数与交互回调。
export interface DockRenderOptions {
  plugins: PluginView[];
  presets: PresetView[];
  dock: DockConfig;
  activePluginId: string | null;
  activePresetId: string | null;
  onSelectPlugin(plugin: PluginView): void;
  onSelectPreset(preset: PresetView): void;
  onReorder(items: DockItem[]): void;
}

const BUTTON_BASE =
  "relative flex h-14 w-14 shrink-0 items-center justify-center overflow-hidden rounded-xl text-lg font-semibold transition-colors";
const BUTTON_IDLE = `${BUTTON_BASE} border border-slate-200 bg-white shadow-sm hover:border-sky-400`;
const BUTTON_ACTIVE = `${BUTTON_BASE} border-2 border-sky-500 bg-white shadow-md`;

/// 渲染程序坞到指定容器；容器自身需已具备尺寸与布局样式。
export function renderDock(container: HTMLElement, options: DockRenderOptions): void {
  const entries = buildDockEntries(options.plugins, options.presets, options.dock.items);
  container.textContent = "";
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
    const color = hashTextIconColor(entry.title);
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
}

// 插件有可用图标时优先显示图标，否则退回首字文字图标。
function appendPluginIcon(button: HTMLButtonElement, plugin: PluginView): void {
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
