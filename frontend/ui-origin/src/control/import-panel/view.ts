// 导入项列表渲染：阶段文案、进度条与候选/结果摘要。

import type { ImportResourceKind } from "@cogx/shared/types/ImportResourceKind";
import { t } from "@src/i18n";
import { clearElement, createElement } from "@src/ui/dom";
import type { UploadItem } from "@src/control/import-panel/types";

export function stageText(item: UploadItem): string {
  if (item.stage === "uploading") {
    return item.progress !== null
      ? t("importPanel.stageUploadingPct", { percent: item.progress })
      : t("importPanel.stageUploading");
  }
  if (item.stage === "extracting") {
    return item.kind === "zip"
      ? t("importPanel.stageExtractingZip")
      : t("importPanel.stageExtracting");
  }
  if (item.stage === "ready") {
    return t("importPanel.stageReady");
  }
  if (item.stage === "importing") {
    return item.progress !== null
      ? t("importPanel.stageImportingPct", { percent: item.progress })
      : t("importPanel.stageImporting");
  }
  if (item.stage === "done") {
    return t("importPanel.stageDone");
  }
  return t("importPanel.stageFailed");
}

export function stageTone(item: UploadItem): string {
  if (item.stage === "done") {
    return "text-emerald-600";
  }
  if (item.stage === "failed") {
    return "text-rose-600";
  }
  return "text-slate-500";
}

export function appendProgressBar(container: HTMLElement, item: UploadItem): void {
  const active =
    item.stage === "uploading" || item.stage === "extracting" || item.stage === "importing";
  if (!active) {
    return;
  }
  const track = createElement("div", "mt-1 h-1.5 w-full overflow-hidden rounded bg-slate-200");
  const fill = createElement("div", "h-full bg-sky-500 transition-all");
  if (item.progress !== null) {
    fill.style.width = `${item.progress}%`;
  } else {
    fill.className = "h-full w-full animate-pulse bg-sky-500/60";
  }
  track.appendChild(fill);
  container.appendChild(track);
}

// 单条资源摘要：统一“类型 原名（标题）→ 最终名”，主题有额外标题时一并展示。
export function resourceLine(
  kind: ImportResourceKind,
  originalName: string,
  finalName: string,
  title: string | null,
): string {
  const label = t(kind === "theme" ? "importPanel.kindTheme" : "importPanel.kindPlugin");
  const trimmedTitle = title?.trim() ?? "";
  if (kind === "theme" && trimmedTitle.length > 0 && trimmedTitle !== originalName) {
    return `${label} ${originalName}（${trimmedTitle}）→ ${finalName}`;
  }
  return `${label} ${originalName} → ${finalName}`;
}

export function appendSummary(container: HTMLElement, item: UploadItem): void {
  if (item.stage === "ready") {
    if (item.candidates.length === 0) {
      container.appendChild(
        createElement("p", "text-[11px] text-amber-600", t("importPanel.noCandidates")),
      );
      return;
    }
    const names: string[] = [];
    for (const candidate of item.candidates) {
      names.push(
        resourceLine(
          candidate.kind,
          candidate.original_name,
          candidate.resource_name,
          candidate.title,
        ),
      );
    }
    container.appendChild(
      createElement(
        "p",
        "text-[11px] text-slate-600",
        t("importPanel.willImport", { names: names.join(t("common.listSeparator")) }),
      ),
    );
    if (item.kind === "html") {
      appendHtmlRenameFields(container, item);
    }
    return;
  }
  if (item.stage === "done") {
    const names: string[] = [];
    for (const result of item.results) {
      names.push(resourceLine("plugin", result.original_name, result.plugin_name, null));
    }
    for (const theme of item.themeResults) {
      names.push(resourceLine("theme", theme.original_name, theme.theme_name, null));
    }
    const text =
      names.length > 0
        ? t("importPanel.imported", { names: names.join(t("common.listSeparator")) })
        : t("importPanel.importDone");
    container.appendChild(createElement("p", "text-[11px] text-emerald-600", text));
    return;
  }
  if (item.stage === "failed") {
    container.appendChild(createElement("p", "text-[11px] text-rose-600", item.error));
  }
}

// 单 HTML 导入的二次命名输入：只更新条目草稿，不触发整表重绘以保持输入焦点。
function appendHtmlRenameFields(container: HTMLElement, item: UploadItem): void {
  const inputClass =
    "w-52 rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
  const wrapper = createElement("div", "mt-1 flex flex-wrap items-center gap-2");
  const titleInput = createElement("input", inputClass);
  titleInput.placeholder = t("importPanel.titlePlaceholder");
  titleInput.value = item.titleDraft;
  titleInput.addEventListener("input", () => {
    item.titleDraft = titleInput.value;
  });
  const nameInput = createElement("input", inputClass);
  nameInput.placeholder = t("importPanel.namePlaceholder");
  nameInput.value = item.pluginNameDraft;
  nameInput.addEventListener("input", () => {
    item.pluginNameDraft = nameInput.value;
  });
  wrapper.appendChild(titleInput);
  wrapper.appendChild(nameInput);
  container.appendChild(wrapper);
}

// 全量重绘条目列表：空列表时只清空容器。
export function renderItems(listBox: HTMLElement, items: UploadItem[]): void {
  clearElement(listBox);
  if (items.length === 0) {
    return;
  }
  for (const item of items) {
    const card = createElement(
      "div",
      "flex flex-col gap-0.5 rounded border border-slate-200 bg-slate-50 px-2 py-1.5",
    );
    const row = createElement("div", "flex items-center justify-between gap-2");
    row.appendChild(
      createElement("span", "truncate text-[11px] font-medium text-slate-800", item.displayName),
    );
    const tone = stageTone(item);
    row.appendChild(createElement("span", `shrink-0 text-[10px] ${tone}`, stageText(item)));
    card.appendChild(row);
    appendProgressBar(card, item);
    appendSummary(card, item);
    listBox.appendChild(card);
  }
}
