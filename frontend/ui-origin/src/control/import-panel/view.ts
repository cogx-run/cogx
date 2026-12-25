// 导入项列表渲染：阶段文案、进度条与候选/结果摘要。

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

export function appendSummary(container: HTMLElement, item: UploadItem): void {
  if (item.stage === "ready") {
    if (item.candidates.length === 0) {
      container.appendChild(
        createElement("p", "text-[11px] text-amber-600", t("importPanel.noCandidates")),
      );
      return;
    }
    const names: string[] = [];
    for (const draft of item.candidateDrafts) {
      names.push(`${draft.originalName} → ${draft.pluginName}`);
    }
    container.appendChild(
      createElement(
        "p",
        "text-[11px] text-slate-600",
        t("importPanel.willImport", { names: names.join(t("common.listSeparator")) }),
      ),
    );
    appendCandidateRenameFields(container, item);
    return;
  }
  if (item.stage === "done") {
    const names: string[] = [];
    for (const result of item.results) {
      names.push(`${result.original_name} → ${result.plugin_name}`);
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

// 候选二次命名输入：目录名对所有候选可编辑，标题仅单 HTML 显示；输入只更新草稿避免重绘失焦。
function appendCandidateRenameFields(container: HTMLElement, item: UploadItem): void {
  const inputClass =
    "w-44 rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
  for (const draft of item.candidateDrafts) {
    const row = createElement("div", "mt-1 flex flex-wrap items-center gap-2");
    row.appendChild(
      createElement("span", "max-w-40 truncate text-[11px] text-slate-600", draft.originalName),
    );
    if (item.kind === "html") {
      const titleInput = createElement("input", inputClass);
      titleInput.placeholder = t("importPanel.titlePlaceholder");
      titleInput.value = draft.title;
      titleInput.addEventListener("input", () => {
        draft.title = titleInput.value;
      });
      row.appendChild(titleInput);
    }
    const nameInput = createElement("input", inputClass);
    nameInput.placeholder = t("importPanel.namePlaceholder");
    nameInput.value = draft.pluginName;
    nameInput.addEventListener("input", () => {
      draft.pluginName = nameInput.value;
    });
    row.appendChild(nameInput);
    container.appendChild(row);
  }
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
