// 控制中心的源码导入面板：页面内原生拖放/选择上传到缓存区，再批量导入到工作区。

import type { HostClient } from "@cogx/ui-api";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type {
  DirectoryUploadFile,
  FolderUploadPlan,
  ImportUploadKind,
  RawFolderEntry,
  UploadProgress,
} from "@src/upload";
import { errorMessage } from "@cogx/ui-api";
import { normalizeFolderEntries, uploadDirectory, uploadSingleFile } from "@src/upload";
import { t } from "@src/i18n";
import { collectDroppedEntries } from "@src/ui/drop-entries";
import { createUploadScheduler } from "@src/control/import-panel/queue";
import {
  bindImportPanelEvents,
  createImportPanelElements,
  setImportPanelNotice,
} from "@src/control/import-panel/elements";
import type { ImportPanelElements } from "@src/control/import-panel/elements";
import type { ImportPanel, ImportPanelHooks, UploadItem } from "@src/control/import-panel/types";
import { DROP_ZONE_BASE, MAX_CONCURRENT_UPLOADS } from "@src/control/import-panel/types";
import { renderItems as renderList } from "@src/control/import-panel/view";
import { applyImportOutcomes } from "@src/control/import-panel/outcomes";
import {
  composeClipboardHtml,
  readClipboardTitle,
  sanitizeClipboardFileBase,
} from "@src/control/import-panel/clipboard-html";
import { applyImportProgress } from "@src/control/import-panel/progress";

export type { ImportPanel, ImportPanelHooks } from "@src/control/import-panel/types";

// 创建源码导入面板并返回挂载元素与推送处理入口。
export function createImportPanel(client: HostClient, hooks: ImportPanelHooks): ImportPanel {
  const { api } = client;
  let nextKey = 1;
  let importing = false;
  let lastAutoClipboardTitle = "";
  const items: UploadItem[] = [];
  const scheduler = createUploadScheduler(MAX_CONCURRENT_UPLOADS);

  const elements: ImportPanelElements = createImportPanelElements();
  const {
    section,
    title,
    hint,
    importButton,
    dropZone,
    dropLine,
    dropSub,
    zipButton,
    htmlButton,
    folderButton,
    clipboardTitle,
    clipboardName,
    clipboardButton,
    clipboardInput,
    listBox,
  } = elements;

  function setNotice(message: string | null): void {
    setImportPanelNotice(elements, message);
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
    clipboardTitle.placeholder = t("importPanel.titlePlaceholder");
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

  async function prepareItem(item: UploadItem, stagingId: string): Promise<void> {
    item.stagingId = stagingId;
    item.stage = "extracting";
    item.progress = null;
    renderItems();
    try {
      const prepared = await api.plugin.import.prepare({ staging_id: stagingId });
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
    scheduler.schedule(async () => {
      try {
        const stagingId = await uploadSingleFile(api.file, file, kind, {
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
    scheduler.schedule(async () => {
      try {
        const stagingId = await uploadDirectory(api.file, folderName, files, {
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
      const result = await api.plugin.import.commit({
        workspace_id: workspaceId,
        staging_ids: stagingIds,
      });
      applyImportOutcomes(readyItems, result.outcomes);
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

  // 粘贴内容变化时自动读取标题；用户手动改过标题后不再覆盖。
  function syncClipboardTitle(): void {
    const derived = readClipboardTitle(clipboardInput.value);
    if (
      clipboardTitle.value.trim().length === 0 ||
      clipboardTitle.value === lastAutoClipboardTitle
    ) {
      clipboardTitle.value = derived;
    }
    lastAutoClipboardTitle = derived;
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
    const htmlTitle = readClipboardTitle(html);
    const title = clipboardTitle.value.trim() || htmlTitle;
    const pluginName = clipboardName.value.trim();
    const composedHtml = title.length > 0 ? composeClipboardHtml(html, title) : html;
    const fileBase =
      sanitizeClipboardFileBase(pluginName) || sanitizeClipboardFileBase(title) || "clipboard";
    const file = new File([composedHtml], `${fileBase}.html`, { type: "text/html" });
    const item: UploadItem = {
      key: `item-${nextKey}`,
      displayName: title.length > 0 ? title : pluginName || t("importPanel.clipboardName"),
      kind: "html",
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
    try {
      const stagingId = await uploadSingleFile(api.file, file, "html", {
        onProgress: (progress) => updateProgress(item, progress),
      });
      await prepareItem(item, stagingId);
      if (item.stage !== "ready" || item.stagingId === null) {
        render();
        return;
      }
      item.stage = "importing";
      item.progress = null;
      renderItems();
      const result = await api.plugin.import.commit({
        workspace_id: workspaceId,
        staging_ids: [item.stagingId],
      });
      applyImportOutcomes([item], result.outcomes);
      const outcome = result.outcomes[0];
      if (outcome !== undefined && outcome.ok) {
        item.displayName = outcome.source_name;
        clipboardInput.value = "";
        clipboardTitle.value = "";
        clipboardName.value = "";
        lastAutoClipboardTitle = "";
      }
    } catch (error) {
      failItem(item, errorMessage(error));
    }
    renderItems();
    renderHeader();
    await hooks.onImported();
  }

  // 列表数据在闭包内维护，渲染细节交给 view 子模块。
  function renderItems(): void {
    renderList(listBox, items);
  }

  function handlePush(event: string, data: JsonValue): boolean {
    if (event !== "import-progress") {
      return false;
    }
    applyImportProgress(items, data);
    renderItems();
    return true;
  }

  bindImportPanelEvents(elements, {
    onZipFiles: (files) => {
      enqueueSelectedFiles(files, "zip");
    },
    onHtmlFiles: (files) => {
      enqueueSelectedFiles(files, "html");
    },
    onFolderFiles: (files) => {
      enqueueFolderInput(files);
    },
    onDrop: (event) => {
      void handleDrop(event).catch((error: unknown) => {
        setNotice(errorMessage(error));
      });
    },
    onImportClick: () => {
      void runBatchImport();
    },
    onClipboardInput: () => {
      syncClipboardTitle();
    },
    onClipboardClick: () => {
      void runClipboardImport();
    },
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
