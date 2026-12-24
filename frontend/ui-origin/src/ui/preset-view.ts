// 分屏预设视口渲染：主窗内嵌与独立 presets.html 共用。
// 2/3/4 槽固定均分：two = 左右各半；three = 左侧整列 + 右侧上下；four = 2×2。

import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";

/// 预设视口渲染参数。
export interface PresetViewportOptions {
  preset: PresetView;
  plugins: PluginViewModel[];
  onOpenPlugin(pluginId: string): void;
  onReopenSlot(pluginId: string): void;
}

/// 渲染预设视口：骨架按预设与布局固定，单元格就地更新，已显示的 iframe 不重复加载。
export function renderPresetViewport(container: HTMLElement, options: PresetViewportOptions): void {
  const { preset } = options;
  const pluginById = new Map<string, PluginViewModel>();
  for (const plugin of options.plugins) {
    pluginById.set(plugin.plugin_id, plugin);
  }
  const skeletonKey = `${preset.preset_id}|${preset.layout}|${preset.panel_slots.length}`;
  if (container.dataset["skeletonKey"] !== skeletonKey) {
    container.textContent = "";
    container.dataset["skeletonKey"] = skeletonKey;
    container.classList.add("flex", "h-full", "w-full", "flex-col", "bg-slate-200");
    const grid = createElement("div", "min-h-0 flex-1 grid gap-1 p-1");
    grid.style.gridTemplateColumns = "1fr 1fr";
    grid.style.gridTemplateRows = preset.layout === "two" ? "1fr" : "1fr 1fr";
    container.appendChild(grid);
    for (let index = 0; index < preset.panel_slots.length; index += 1) {
      const cell = createElement(
        "div",
        "relative min-h-0 min-w-0 overflow-hidden rounded-md bg-slate-100",
      );
      cell.dataset["slotIndex"] = String(index);
      if (preset.layout === "three" && index === 0) {
        cell.style.gridRow = "span 2";
      }
      grid.appendChild(cell);
    }
    const soloBar = createElement(
      "div",
      "hidden shrink-0 flex-wrap items-center gap-2 border-t border-slate-700 bg-slate-900 px-3 py-1.5",
    );
    soloBar.dataset["soloBar"] = "true";
    container.appendChild(soloBar);
  }
  const cells = Array.from(container.querySelectorAll<HTMLElement>("[data-slot-index]"));
  for (let index = 0; index < preset.panel_slots.length; index += 1) {
    const cell = cells[index];
    if (cell === undefined) {
      continue;
    }
    const pluginId = preset.panel_slots[index] ?? null;
    updatePanelCell(cell, pluginId, options, pluginById);
  }
  const soloBar = container.querySelector<HTMLElement>("[data-solo-bar]");
  if (soloBar !== null) {
    updateSoloBar(soloBar, options, pluginById);
  }
}

// 更新单个普通槽单元格：能显示 iframe 时原地保留，其余状态重建占位页。
function updatePanelCell(
  cell: HTMLElement,
  pluginId: string | null,
  options: PresetViewportOptions,
  pluginById: Map<string, PluginViewModel>,
): void {
  const { preset } = options;
  if (pluginId === null) {
    renderPlaceholder(cell, t("presetView.emptySlot"), null, null);
    return;
  }
  const plugin = pluginById.get(pluginId);
  const invalidReason = describeInvalid(plugin);
  if (invalidReason !== null) {
    renderPlaceholder(
      cell,
      t("presetView.cannotStart", { reason: invalidReason }),
      t("presetView.viewReason"),
      () => options.onOpenPlugin(pluginId),
    );
    return;
  }
  if (plugin === undefined) {
    return;
  }
  const isHere =
    plugin.running &&
    plugin.running_mode === "dock" &&
    plugin.running_preset_id === preset.preset_id;
  if (isHere) {
    const existing = cell.querySelector<HTMLIFrameElement>("iframe[data-plugin-id]");
    if (
      existing !== null &&
      existing.dataset["pluginId"] === plugin.plugin_id &&
      cell.dataset["slotMode"] === "frame"
    ) {
      return;
    }
    cell.textContent = "";
    cell.dataset["slotMode"] = "frame";
    delete cell.dataset["placeholderMarker"];
    const frame = document.createElement("iframe");
    frame.className = "h-full w-full border-0 bg-white";
    frame.title = plugin.title;
    frame.dataset["pluginId"] = plugin.plugin_id;
    frame.src = `http://${plugin.domain}:${window.location.port}/`;
    cell.appendChild(frame);
    return;
  }
  if (plugin.running) {
    renderPlaceholder(cell, t("presetView.runningElsewhere"), t("presetView.reopenHere"), () =>
      options.onReopenSlot(pluginId),
    );
    return;
  }
  renderPlaceholder(cell, t("presetView.waiting"), null, null);
}

// 渲染单元格占位页；如果已经是同一占位状态不重建 DOM。
function renderPlaceholder(
  cell: HTMLElement,
  message: string,
  buttonText: string | null,
  onClick: (() => void) | null,
): void {
  if (cell.dataset["slotMode"] === "placeholder" && cell.dataset["placeholderMarker"] === message) {
    return;
  }
  cell.textContent = "";
  cell.dataset["slotMode"] = "placeholder";
  cell.dataset["placeholderMarker"] = message;
  const box = createElement(
    "div",
    "flex h-full w-full flex-col items-center justify-center gap-2 p-4 text-center",
  );
  box.appendChild(createElement("p", "text-xs text-slate-600", message));
  if (buttonText !== null && onClick !== null) {
    const button = createElement(
      "button",
      "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500",
      buttonText,
    );
    button.type = "button";
    button.addEventListener("click", onClick);
    box.appendChild(button);
  }
  cell.appendChild(box);
}

// 更新底部 Solo 槽栏：没有 Solo 槽时隐藏。
function updateSoloBar(
  soloBar: HTMLElement,
  options: PresetViewportOptions,
  pluginById: Map<string, PluginViewModel>,
): void {
  const { preset } = options;
  soloBar.textContent = "";
  if (preset.solo_slots.length === 0) {
    soloBar.className = "hidden";
    return;
  }
  soloBar.className =
    "flex shrink-0 flex-wrap items-center gap-2 border-t border-slate-700 bg-slate-900 px-3 py-1.5";
  soloBar.appendChild(
    createElement("span", "text-[11px] font-medium text-slate-300", t("presetView.soloSlots")),
  );
  for (const pluginId of preset.solo_slots) {
    const plugin = pluginById.get(pluginId);
    const item = createElement(
      "div",
      "flex items-center gap-2 rounded border border-slate-700 bg-slate-800 px-2 py-1 text-[11px] text-slate-200",
    );
    item.appendChild(createElement("span", "text-slate-100", plugin?.title ?? pluginId));
    const invalidReason = describeInvalid(plugin);
    if (invalidReason !== null) {
      item.appendChild(createElement("span", "text-amber-400", t("presetView.cannotStartShort")));
      const button = createElement(
        "button",
        "rounded border border-slate-500 px-1.5 py-0.5 text-[10px] text-slate-100 hover:border-sky-400",
        t("presetView.viewReason"),
      );
      button.type = "button";
      button.addEventListener("click", () => options.onOpenPlugin(pluginId));
      item.appendChild(button);
    } else if (
      plugin !== undefined &&
      plugin.running &&
      plugin.running_preset_id === preset.preset_id &&
      plugin.running_mode === "solo"
    ) {
      item.appendChild(createElement("span", "text-emerald-400", t("presetView.runningInWindow")));
    } else if (plugin !== undefined && plugin.running) {
      item.appendChild(
        createElement("span", "text-amber-300", t("presetView.runningElsewhereShort")),
      );
      const button = createElement(
        "button",
        "rounded border border-slate-500 px-1.5 py-0.5 text-[10px] text-slate-100 hover:border-sky-400",
        t("presetView.reopenHere"),
      );
      button.type = "button";
      button.addEventListener("click", () => options.onReopenSlot(pluginId));
      item.appendChild(button);
    } else {
      item.appendChild(createElement("span", "text-slate-400", t("presetView.waiting")));
    }
    soloBar.appendChild(item);
  }
}

// 返回插件无法启动的当前语言原因；可启动时返回 null。
function describeInvalid(plugin: PluginViewModel | undefined): string | null {
  if (plugin === undefined || !plugin.installed) {
    return t("presetView.reasonNotInstalled");
  }
  if (!plugin.favorited) {
    return t("presetView.reasonNotFavorited");
  }
  if (!plugin.enabled) {
    return t("presetView.reasonDisabled");
  }
  return null;
}
