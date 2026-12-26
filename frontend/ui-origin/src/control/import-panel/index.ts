// 控制中心的源码导入面板：选择路径由 Rust 直接读盘，拖放与剪贴板走 HTTP 缓存上传，再批量导入。

import type { HostClient } from "@cogx/ui-api";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { ImportStagingOverride } from "@cogx/shared/types/ImportStagingOverride";
import type { DirectoryUploadFile, ImportUploadKind, UploadProgress } from "@src/upload";
import { errorMessage } from "@cogx/ui-api";
import { uploadDirectory, uploadSingleFile } from "@src/upload";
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
import { applyImportProgress } from "@src/control/import-panel/progress";

export type { ImportPanel, ImportPanelHooks } from "@src/control/import-panel/types";

// 取路径最后一段作为导入项显示名；统一兼容 / 与 \。
function pathBaseName(path: string): string {
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/");
  return parts[parts.length - 1] ?? path;
}

// 通过扩展名推断本地路径的导入类型：zip、单 HTML 或目录。
function inferPathKind(path: string): "zip" | "html" | "directory" {
  const lower = path.toLowerCase();
  if (lower.endsWith(".zip")) {
    return "zip";
  }
  if (lower.endsWith(".html") || lower.endsWith(".htm")) {
    return "html";
  }
  return "directory";
}

// 创建源码导入面板并返回挂载元素与推送处理入口。
export function createImportPanel(client: HostClient, hooks: ImportPanelHooks): ImportPanel {
  const { api } = client;
  let nextKey = 1;
  let importing = false;
  let picking = false;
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
    clipboardButton,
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

  function createItem(displayName: string, kind: UploadItem["kind"]): UploadItem {
    const item: UploadItem = {
      key: `item-${nextKey}`,
      displayName,
      kind,
      stage: "uploading",
      progress: 0,
      stagingId: null,
      candidates: [],
      results: [],
      themeResults: [],
      error: "",
      titleDraft: "",
      pluginNameDraft: "",
    };
    nextKey += 1;
    return item;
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
    clipboardButton.textContent = t("importPanel.clipboardButton");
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
      if (item.kind === "html" && prepared.candidates.length === 1) {
        const candidate = prepared.candidates[0];
        item.titleDraft = candidate.title ?? candidate.original_name;
        item.pluginNameDraft = candidate.resource_name;
      }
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
    const item = createItem(file.name, kind);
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
    const item = createItem(
      folderName.length > 0 ? folderName : t("importPanel.folderFallback"),
      "directory",
    );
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

  // 本地路径批量导入：Rust 直接读盘建暂存会话，再逐个 prepare 进入待导入状态。
  async function importPaths(paths: string[]): Promise<void> {
    if (paths.length === 0) {
      return;
    }
    try {
      const result = await api.plugin.import.from_paths({ paths });
      for (const outcome of result.outcomes) {
        const path = typeof outcome.path === "string" ? outcome.path : "";
        if (!outcome.ok || outcome.staging_id === null || outcome.staging_id === undefined) {
          const reason =
            outcome.error_message ?? outcome.error_code ?? t("importPanel.missingOutcome");
          setNotice(`${pathBaseName(path)}: ${reason}`);
          continue;
        }
        const item = createItem(pathBaseName(path), inferPathKind(path));
        item.stagingId = outcome.staging_id;
        items.push(item);
        renderItems();
        await prepareItem(item, outcome.staging_id);
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function pickZipPaths(): Promise<void> {
    if (picking || ensureWorkspaceId() === null) {
      return;
    }
    picking = true;
    try {
      const result = await api.dialog.pick_files({
        title: t("importPanel.pickZip"),
        extensions: ["zip"],
      });
      await importPaths(result.paths);
    } catch (error) {
      setNotice(errorMessage(error));
    } finally {
      picking = false;
    }
  }

  async function pickHtmlPaths(): Promise<void> {
    if (picking || ensureWorkspaceId() === null) {
      return;
    }
    picking = true;
    try {
      const result = await api.dialog.pick_files({
        title: t("importPanel.pickHtml"),
        extensions: ["html", "htm"],
      });
      await importPaths(result.paths);
    } catch (error) {
      setNotice(errorMessage(error));
    } finally {
      picking = false;
    }
  }

  async function pickFolderPath(): Promise<void> {
    if (picking || ensureWorkspaceId() === null) {
      return;
    }
    picking = true;
    try {
      const result = await api.dialog.pick_directory({ title: t("importPanel.pickFolder") });
      if (result.path !== null) {
        await importPaths([result.path]);
      }
    } catch (error) {
      setNotice(errorMessage(error));
    } finally {
      picking = false;
    }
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

  // 剪贴板导入：UI 只把原始 HTML 交给 Rust 缓存，标题与目录名在 prepare 后由用户确认。
  async function runClipboardImport(): Promise<void> {
    if (picking || ensureWorkspaceId() === null) {
      return;
    }
    if (
      typeof navigator === "undefined" ||
      navigator.clipboard === undefined ||
      typeof navigator.clipboard.readText !== "function"
    ) {
      setNotice(t("importPanel.clipboardUnsupported"));
      return;
    }
    picking = true;
    let html = "";
    try {
      html = await navigator.clipboard.readText();
    } catch (error) {
      setNotice(t("importPanel.clipboardReadFailed", { message: errorMessage(error) }));
      return;
    } finally {
      picking = false;
    }
    if (html.trim().length === 0) {
      setNotice(t("importPanel.pasteHtml"));
      return;
    }
    const file = new File([html], "clipboard.html", { type: "text/html" });
    const item = createItem(t("importPanel.clipboardName"), "html");
    items.push(item);
    renderItems();
    scheduler.schedule(async () => {
      try {
        const stagingId = await uploadSingleFile(api.file, file, "html", {
          onProgress: (progress) => updateProgress(item, progress),
        });
        await prepareItem(item, stagingId);
      } catch (error) {
        failItem(item, errorMessage(error));
      }
    });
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
    const overrides: ImportStagingOverride[] = [];
    for (const item of items) {
      if (item.stage !== "ready" || item.stagingId === null) {
        continue;
      }
      readyItems.push(item);
      stagingIds.push(item.stagingId);
      if (item.kind === "html") {
        const override: ImportStagingOverride = { staging_id: item.stagingId };
        const title = item.titleDraft.trim();
        const pluginName = item.pluginNameDraft.trim();
        if (title.length > 0) {
          override.title = title;
        }
        if (pluginName.length > 0) {
          override.plugin_name = pluginName;
        }
        overrides.push(override);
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
      const params: {
        workspace_id: string;
        staging_ids: string[];
        overrides?: ImportStagingOverride[];
      } = {
        workspace_id: workspaceId,
        staging_ids: stagingIds,
      };
      if (overrides.length > 0) {
        params.overrides = overrides;
      }
      const result = await api.plugin.import.commit(params);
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
    onZipClick: () => {
      void pickZipPaths();
    },
    onHtmlClick: () => {
      void pickHtmlPaths();
    },
    onFolderClick: () => {
      void pickFolderPath();
    },
    onDrop: (event) => {
      void handleDrop(event).catch((error: unknown) => {
        setNotice(errorMessage(error));
      });
    },
    onImportClick: () => {
      void runBatchImport();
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
