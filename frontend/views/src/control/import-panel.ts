// 控制中心的源码导入面板：页面内原生拖放/选择上传到缓存区，再批量导入到工作区。

import type { HostClient } from "@src/api/client";
import type { ImportCandidateView } from "@shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@shared/types/ImportOutcomeView";
import type { ImportedPluginView } from "@shared/types/ImportedPluginView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type {
  DirectoryUploadFile,
  FolderUploadPlan,
  ImportUploadKind,
  RawFolderEntry,
  UploadProgress,
} from "@src/api/upload";
import { errorMessage } from "@src/api/error";
import {
  describeImportFailure,
  normalizeFolderEntries,
  uploadDirectory,
  uploadSingleFile,
} from "@src/api/upload";
import { t } from "@src/i18n";
import { clearElement, createElement } from "@src/ui/dom";
import { collectDroppedEntries } from "@src/ui/drop-entries";

/// 面板与所在页面之间的挂钩：当前打开的工作区与导入完成后的刷新。
export interface ImportPanelHooks {
  getWorkspaceId(): string | null;
  onImported(): Promise<void>;
}

/// 导入面板对外接口：挂载元素、消费进度推送、刷新工作区可用状态与卸载清理。
export interface ImportPanel {
  element: HTMLElement;
  handlePush(event: string, data: JsonValue): boolean;
  refresh(): void;
  dispose(): void;
}

type ItemStage = "uploading" | "extracting" | "ready" | "importing" | "done" | "failed";

interface UploadItem {
  key: string;
  displayName: string;
  kind: "zip" | "html" | "directory";
  stage: ItemStage;
  progress: number | null;
  stagingId: string | null;
  candidates: ImportCandidateView[];
  results: ImportedPluginView[];
  error: string;
}

interface DirectoryInputElement extends HTMLInputElement {
  webkitdirectory: boolean;
}

const MAX_CONCURRENT_UPLOADS = 2;
const DROP_ZONE_BASE =
  "flex flex-col items-center justify-center gap-1 rounded border border-dashed border-slate-300 bg-slate-50 px-3 py-4 text-center text-[11px] text-slate-500";
const DROP_ZONE_ACTIVE =
  "flex flex-col items-center justify-center gap-1 rounded border border-dashed border-sky-400 bg-sky-50 px-3 py-4 text-center text-[11px] text-sky-700";

// 创建源码导入面板并返回挂载元素与推送处理入口。
export function createImportPanel(client: HostClient, hooks: ImportPanelHooks): ImportPanel {
  const { api, bootstrap } = client;
  let nextKey = 1;
  let activeUploads = 0;
  let importing = false;
  const items: UploadItem[] = [];
  const uploadQueue: Array<() => Promise<void>> = [];

  const section = createElement(
    "section",
    "flex flex-col gap-3 rounded border border-slate-200 bg-slate-50/70 p-3",
  );
  const headerRow = createElement("div", "flex items-center justify-between gap-2");
  const title = createElement("h2", "text-xs font-medium text-slate-600", t("importPanel.title"));
  const hint = createElement("span", "text-[11px] text-slate-500");
  const importButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-[11px] font-medium text-white hover:bg-sky-500 disabled:cursor-not-allowed disabled:bg-slate-200 disabled:text-slate-400",
    t("importPanel.importButton"),
  );
  importButton.type = "button";
  headerRow.appendChild(title);
  headerRow.appendChild(hint);
  headerRow.appendChild(importButton);
  section.appendChild(headerRow);

  const dropZone = createElement("div", DROP_ZONE_BASE);
  const dropLine = createElement("span", "", t("importPanel.dropLine"));
  const dropSub = createElement("span", "text-[10px] text-slate-500", t("importPanel.dropSub"));
  dropZone.appendChild(dropLine);
  dropZone.appendChild(dropSub);
  section.appendChild(dropZone);

  const controlsRow = createElement("div", "flex flex-wrap items-center gap-2");
  const zipButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.pickZip"),
  );
  zipButton.type = "button";
  const htmlButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.pickHtml"),
  );
  htmlButton.type = "button";
  const folderButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.pickFolder"),
  );
  folderButton.type = "button";
  controlsRow.appendChild(zipButton);
  controlsRow.appendChild(htmlButton);
  controlsRow.appendChild(folderButton);
  section.appendChild(controlsRow);

  const zipInput = createElement("input");
  zipInput.type = "file";
  zipInput.accept = ".zip";
  zipInput.multiple = true;
  zipInput.className = "hidden";
  const htmlInput = createElement("input");
  htmlInput.type = "file";
  htmlInput.accept = ".html,.htm";
  htmlInput.multiple = true;
  htmlInput.className = "hidden";
  const folderInput = createElement("input");
  folderInput.type = "file";
  folderInput.multiple = true;
  folderInput.className = "hidden";
  (folderInput as DirectoryInputElement).webkitdirectory = true;
  section.appendChild(zipInput);
  section.appendChild(htmlInput);
  section.appendChild(folderInput);

  const clipboardRow = createElement("div", "flex flex-col gap-2");
  const clipboardTop = createElement("div", "flex items-center gap-2");
  const clipboardName = createElement(
    "input",
    "w-48 rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none",
  );
  clipboardName.placeholder = t("importPanel.namePlaceholder");
  const clipboardButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.clipboardButton"),
  );
  clipboardButton.type = "button";
  clipboardTop.appendChild(clipboardName);
  clipboardTop.appendChild(clipboardButton);
  const clipboardInput = createElement(
    "textarea",
    "h-16 w-full resize-y rounded border border-slate-300 bg-white px-2 py-1 font-mono text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none",
  );
  clipboardInput.placeholder = t("importPanel.clipboardPlaceholder");
  clipboardRow.appendChild(clipboardTop);
  clipboardRow.appendChild(clipboardInput);
  section.appendChild(clipboardRow);

  const noticeBox = createElement("div", "hidden");
  section.appendChild(noticeBox);
  const listBox = createElement("div", "flex flex-col gap-2");
  section.appendChild(listBox);

  function setNotice(message: string | null): void {
    if (message === null || message.length === 0) {
      noticeBox.className = "hidden";
      noticeBox.textContent = "";
      return;
    }
    noticeBox.className =
      "rounded border border-amber-300 bg-amber-50 px-2 py-1 text-[11px] text-amber-700";
    noticeBox.textContent = message;
  }

  function ensureWorkspaceId(): string | null {
    const workspaceId = hooks.getWorkspaceId();
    if (workspaceId === null) {
      setNotice(t("importPanel.needWorkspace"));
      return null;
    }
    setNotice(null);
    return workspaceId;
  }

  function readyCount(): number {
    let count = 0;
    for (const item of items) {
      if (item.stage === "ready" && item.stagingId !== null) {
        count += 1;
      }
    }
    return count;
  }

  function renderHeader(): void {
    const workspaceAvailable = hooks.getWorkspaceId() !== null;
    hint.textContent = workspaceAvailable ? "" : t("importPanel.pickWorkspaceHint");
    const count = readyCount();
    importButton.textContent =
      count > 0 ? t("importPanel.importButtonCount", { count }) : t("importPanel.importButton");
    importButton.disabled = !workspaceAvailable || importing || count === 0;
  }

  // 语言切换后刷新静态文案与动态列表。
  function refreshTexts(): void {
    title.textContent = t("importPanel.title");
    dropLine.textContent = t("importPanel.dropLine");
    dropSub.textContent = t("importPanel.dropSub");
    zipButton.textContent = t("importPanel.pickZip");
    htmlButton.textContent = t("importPanel.pickHtml");
    folderButton.textContent = t("importPanel.pickFolder");
    clipboardName.placeholder = t("importPanel.namePlaceholder");
    clipboardButton.textContent = t("importPanel.clipboardButton");
    clipboardInput.placeholder = t("importPanel.clipboardPlaceholder");
    render();
  }

  // 按当前状态刷新表头与条目列表。
  function render(): void {
    renderHeader();
    renderItems();
  }

  function updateProgress(item: UploadItem, progress: UploadProgress): void {
    const next =
      progress.total > 0
        ? Math.min(100, Math.max(0, Math.round((progress.loaded / progress.total) * 100)))
        : 0;
    if (item.progress === next) {
      return;
    }
    item.progress = next;
    renderItems();
  }

  function failItem(item: UploadItem, message: string): void {
    item.stage = "failed";
    item.progress = null;
    item.error = message;
    renderItems();
  }

  function pumpUploads(): void {
    while (activeUploads < MAX_CONCURRENT_UPLOADS && uploadQueue.length > 0) {
      const task = uploadQueue.shift();
      if (task === undefined) {
        break;
      }
      activeUploads += 1;
      void task().finally(() => {
        activeUploads -= 1;
        pumpUploads();
      });
    }
  }

  function scheduleUpload(task: () => Promise<void>): void {
    uploadQueue.push(task);
    pumpUploads();
  }

  async function prepareItem(item: UploadItem, stagingId: string): Promise<void> {
    item.stagingId = stagingId;
    item.stage = "extracting";
    item.progress = null;
    renderItems();
    try {
      const prepared = await api.prepareStaging(stagingId);
      item.candidates = prepared.candidates;
      item.stage = "ready";
      item.progress = null;
      renderItems();
    } catch (error) {
      failItem(item, errorMessage(error));
    }
  }

  function enqueueSingleFile(file: File, kind: ImportUploadKind | null): void {
    if (kind === null) {
      setNotice(t("importPanel.unsupportedFile", { name: file.name }));
      return;
    }
    const item: UploadItem = {
      key: `item-${nextKey}`,
      displayName: file.name,
      kind,
      stage: "uploading",
      progress: 0,
      stagingId: null,
      candidates: [],
      results: [],
      error: "",
    };
    nextKey += 1;
    items.push(item);
    renderItems();
    scheduleUpload(async () => {
      try {
        const stagingId = await uploadSingleFile(file, kind, {
          token: bootstrap.token,
          onProgress: (progress) => updateProgress(item, progress),
        });
        await prepareItem(item, stagingId);
      } catch (error) {
        failItem(item, errorMessage(error));
      }
    });
  }

  function enqueueDirectory(folderName: string, files: DirectoryUploadFile[]): void {
    const item: UploadItem = {
      key: `item-${nextKey}`,
      displayName: folderName.length > 0 ? folderName : t("importPanel.folderFallback"),
      kind: "directory",
      stage: "uploading",
      progress: 0,
      stagingId: null,
      candidates: [],
      results: [],
      error: "",
    };
    nextKey += 1;
    items.push(item);
    renderItems();
    scheduleUpload(async () => {
      try {
        const stagingId = await uploadDirectory(folderName, files, {
          token: bootstrap.token,
          onProgress: (progress) => updateProgress(item, progress),
        });
        await prepareItem(item, stagingId);
      } catch (error) {
        failItem(item, errorMessage(error));
      }
    });
  }

  function enqueueSelectedFiles(files: File[], kind: ImportUploadKind): void {
    if (ensureWorkspaceId() === null) {
      return;
    }
    for (const file of files) {
      enqueueSingleFile(file, kind);
    }
  }

  function enqueueFolderInput(files: File[]): void {
    if (ensureWorkspaceId() === null) {
      return;
    }
    const entries: RawFolderEntry[] = [];
    for (const file of files) {
      entries.push({ relativePath: file.webkitRelativePath, file });
    }
    const plan: FolderUploadPlan = normalizeFolderEntries(entries);
    if (plan.files.length === 0) {
      setNotice(t("importPanel.emptyFolderFiles"));
      return;
    }
    enqueueDirectory(plan.folderName, plan.files);
  }

  async function handleDrop(event: DragEvent): Promise<void> {
    event.preventDefault();
    dropZone.className = DROP_ZONE_BASE;
    if (ensureWorkspaceId() === null) {
      return;
    }
    const data = event.dataTransfer;
    if (data === null) {
      return;
    }
    const dropped = await collectDroppedEntries(data);
    for (const entry of dropped) {
      if (entry.kind === "file") {
        enqueueSingleFile(entry.file, entry.uploadKind);
        continue;
      }
      if (entry.files.length === 0) {
        setNotice(t("importPanel.emptyDroppedFolder", { name: entry.folderName }));
        continue;
      }
      enqueueDirectory(entry.folderName, entry.files);
    }
  }

  async function runBatchImport(): Promise<void> {
    if (importing) {
      return;
    }
    const workspaceId = ensureWorkspaceId();
    if (workspaceId === null) {
      return;
    }
    const readyItems: UploadItem[] = [];
    const stagingIds: string[] = [];
    for (const item of items) {
      if (item.stage === "ready" && item.stagingId !== null) {
        readyItems.push(item);
        stagingIds.push(item.stagingId);
      }
    }
    if (readyItems.length === 0) {
      return;
    }
    importing = true;
    for (const item of readyItems) {
      item.stage = "importing";
      item.progress = null;
      item.error = "";
    }
    render();
    try {
      const outcomes = await api.importStaging(workspaceId, stagingIds);
      const outcomeMap = new Map<string, ImportOutcomeView>();
      for (const outcome of outcomes) {
        outcomeMap.set(outcome.staging_id, outcome);
      }
      for (const item of readyItems) {
        const outcome = item.stagingId !== null ? outcomeMap.get(item.stagingId) : undefined;
        if (outcome === undefined) {
          item.stage = "failed";
          item.error = t("importPanel.missingOutcome");
          continue;
        }
        if (outcome.ok) {
          item.stage = "done";
          item.progress = 100;
          item.results = outcome.plugins;
          item.candidates = [];
          continue;
        }
        item.stage = "failed";
        item.progress = null;
        item.error = describeImportFailure(outcome.error_code, outcome.error_message);
      }
    } catch (error) {
      for (const item of readyItems) {
        if (item.stage === "importing") {
          item.stage = "failed";
          item.progress = null;
          item.error = errorMessage(error);
        }
      }
    } finally {
      importing = false;
      render();
      await hooks.onImported();
    }
  }

  async function runClipboardImport(): Promise<void> {
    const workspaceId = ensureWorkspaceId();
    if (workspaceId === null) {
      return;
    }
    const html = clipboardInput.value;
    if (html.trim().length === 0) {
      setNotice(t("importPanel.pasteHtml"));
      return;
    }
    const name = clipboardName.value.trim();
    const item: UploadItem = {
      key: `item-${nextKey}`,
      displayName: name.length > 0 ? name : t("importPanel.clipboardName"),
      kind: "html",
      stage: "importing",
      progress: null,
      stagingId: null,
      candidates: [],
      results: [],
      error: "",
    };
    nextKey += 1;
    items.push(item);
    renderItems();
    try {
      const outcome = await api.importClipboard(
        workspaceId,
        html,
        name.length > 0 ? name : undefined,
      );
      item.displayName = outcome.source_name;
      if (outcome.ok) {
        item.stage = "done";
        item.progress = 100;
        item.results = outcome.plugins;
        clipboardInput.value = "";
        clipboardName.value = "";
      } else {
        item.stage = "failed";
        item.error = describeImportFailure(outcome.error_code, outcome.error_message);
      }
    } catch (error) {
      item.stage = "failed";
      item.error = errorMessage(error);
    }
    renderItems();
    renderHeader();
    await hooks.onImported();
  }

  function stageText(item: UploadItem): string {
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

  function appendProgressBar(container: HTMLElement, item: UploadItem): void {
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

  function appendSummary(container: HTMLElement, item: UploadItem): void {
    if (item.stage === "ready") {
      if (item.candidates.length === 0) {
        container.appendChild(
          createElement("p", "text-[11px] text-amber-600", t("importPanel.noCandidates")),
        );
        return;
      }
      const names: string[] = [];
      for (const candidate of item.candidates) {
        names.push(`${candidate.original_name} → ${candidate.plugin_name}`);
      }
      container.appendChild(
        createElement(
          "p",
          "text-[11px] text-slate-600",
          t("importPanel.willImport", { names: names.join(t("common.listSeparator")) }),
        ),
      );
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

  function stageTone(item: UploadItem): string {
    if (item.stage === "done") {
      return "text-emerald-600";
    }
    if (item.stage === "failed") {
      return "text-rose-600";
    }
    return "text-slate-500";
  }

  function renderItems(): void {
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

  function handlePush(event: string, data: JsonValue): boolean {
    if (event !== "import-progress") {
      return false;
    }
    if (typeof data !== "object" || data === null || Array.isArray(data)) {
      return true;
    }
    const stagingId = data["staging_id"];
    const phase = data["phase"];
    const current = data["current"];
    const total = data["total"];
    if (typeof stagingId !== "string") {
      return true;
    }
    let percent: number | null = null;
    if (typeof current === "number" && typeof total === "number" && total > 0) {
      percent = Math.min(100, Math.max(0, Math.round((current / total) * 100)));
    }
    for (const item of items) {
      if (item.stagingId !== stagingId) {
        continue;
      }
      if (phase === "extracting") {
        item.stage = "extracting";
        item.progress = percent;
      } else if (phase === "importing") {
        item.stage = "importing";
        item.progress = percent;
      }
      break;
    }
    renderItems();
    return true;
  }

  zipButton.addEventListener("click", () => {
    zipInput.click();
  });
  htmlButton.addEventListener("click", () => {
    htmlInput.click();
  });
  folderButton.addEventListener("click", () => {
    folderInput.click();
  });
  zipInput.addEventListener("change", () => {
    const files = Array.from(zipInput.files ?? []);
    zipInput.value = "";
    enqueueSelectedFiles(files, "zip");
  });
  htmlInput.addEventListener("change", () => {
    const files = Array.from(htmlInput.files ?? []);
    htmlInput.value = "";
    enqueueSelectedFiles(files, "html");
  });
  folderInput.addEventListener("change", () => {
    const files = Array.from(folderInput.files ?? []);
    folderInput.value = "";
    enqueueFolderInput(files);
  });
  dropZone.addEventListener("dragover", (event) => {
    event.preventDefault();
    dropZone.className = DROP_ZONE_ACTIVE;
  });
  dropZone.addEventListener("dragleave", () => {
    dropZone.className = DROP_ZONE_BASE;
  });
  dropZone.addEventListener("drop", (event) => {
    dropZone.className = DROP_ZONE_BASE;
    void handleDrop(event).catch((error: unknown) => {
      setNotice(errorMessage(error));
    });
  });
  importButton.addEventListener("click", () => {
    void runBatchImport();
  });
  clipboardButton.addEventListener("click", () => {
    void runClipboardImport();
  });

  const onLanguageChanged = (): void => {
    refreshTexts();
  };
  window.addEventListener("cogx-language-changed", onLanguageChanged);

  render();
  return {
    element: section,
    handlePush,
    refresh() {
      renderHeader();
    },
    dispose() {
      window.removeEventListener("cogx-language-changed", onLanguageChanged);
    },
  };
}
