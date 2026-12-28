<script setup lang="ts">
// 控制中心源码导入面板：拖放/选择路径/剪贴板导入，上传进度、候选确认与批量导入。

import type { ImportStagingOverride } from "@cogx/shared/types/ImportStagingOverride";
import type { DirectoryUploadFile, ImportUploadKind, UploadProgress } from "@src/upload";
import type { UploadItem } from "@src/control/import-panel/types";
import { computed, onBeforeUnmount, ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import { t } from "@src/i18n";
import { uploadDirectory, uploadSingleFile } from "@src/upload";
import { basename } from "@src/ui/format";
import { collectDroppedEntries } from "@src/ui/drop-entries";
import { useControlStore } from "@src/control/context";
import { createUploadScheduler } from "@src/control/import-panel/queue";
import { applyImportOutcomes } from "@src/control/import-panel/outcomes";
import { applyImportProgress } from "@src/control/import-panel/progress";
import {
  DROP_ZONE_ACTIVE,
  DROP_ZONE_BASE,
  MAX_CONCURRENT_UPLOADS,
} from "@src/control/import-panel/types";
import {
  doneSummary,
  isItemActive,
  readySummary,
  stageText,
  stageTone,
} from "@src/control/import-panel/labels";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";
import { Input } from "@src/components/ui/input";

const store = useControlStore();
const items = ref<UploadItem[]>([]);
const notice = ref<string | null>(null);
const importing = ref(false);
const picking = ref(false);
const dragging = ref(false);

let nextKey = 1;
const scheduler = createUploadScheduler(MAX_CONCURRENT_UPLOADS);

const workspaceId = computed<string | null>(() => {
  const workspace = store.selectedWorkspace.value;
  if (workspace === null) {
    return null;
  }
  return workspace.workspace_id;
});

const workspaceAvailable = computed(() => workspaceId.value !== null);

const readyCount = computed(() => {
  let count = 0;
  for (const item of items.value) {
    if (item.stage === "ready" && item.stagingId !== null) {
      count += 1;
    }
  }
  return count;
});

const importLabel = computed(() => {
  if (readyCount.value > 0) {
    return t("importPanel.importButtonCount", { count: readyCount.value });
  }
  return t("importPanel.importButton");
});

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

function ensureWorkspaceId(): string | null {
  const id = workspaceId.value;
  if (id === null) {
    notice.value = t("importPanel.needWorkspace");
    return null;
  }
  notice.value = null;
  return id;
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

// 写入响应式数组并返回数组内的响应式代理，后续字段变更才能触发视图更新。
function pushItem(item: UploadItem): UploadItem {
  const list = items.value;
  list.push(item);
  return list[list.length - 1] ?? item;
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
}

function failItem(item: UploadItem, message: string): void {
  item.stage = "failed";
  item.progress = null;
  item.error = message;
}

async function prepareItem(item: UploadItem, stagingId: string): Promise<void> {
  item.stagingId = stagingId;
  item.stage = "extracting";
  item.progress = null;
  try {
    const prepared = await store.client.api.plugin.import.prepare({ staging_id: stagingId });
    item.candidates = prepared.candidates;
    if (item.kind === "html" && prepared.candidates.length === 1) {
      const candidate = prepared.candidates[0];
      item.titleDraft = candidate.title ?? candidate.original_name;
      item.pluginNameDraft = candidate.resource_name;
    }
    item.stage = "ready";
    item.progress = null;
  } catch (error) {
    failItem(item, errorMessage(error));
  }
}

// 排队执行一次上传：统一创建导入项、转发进度并在结束后 prepare。
function enqueueUpload(
  displayName: string,
  kind: UploadItem["kind"],
  upload: (onProgress: (progress: UploadProgress) => void) => Promise<string>,
): void {
  const item = pushItem(createItem(displayName, kind));
  scheduler.schedule(async () => {
    try {
      const stagingId = await upload((progress) => updateProgress(item, progress));
      await prepareItem(item, stagingId);
    } catch (error) {
      failItem(item, errorMessage(error));
    }
  });
}

function enqueueSingleFile(file: File, kind: ImportUploadKind | null): void {
  if (kind === null) {
    notice.value = t("importPanel.unsupportedFile", { name: file.name });
    return;
  }
  enqueueUpload(file.name, kind, (onProgress) =>
    uploadSingleFile(store.client.api.file, file, kind, { onProgress }),
  );
}

function enqueueDirectory(folderName: string, files: DirectoryUploadFile[]): void {
  const name = folderName.length > 0 ? folderName : t("importPanel.folderFallback");
  enqueueUpload(name, "directory", (onProgress) =>
    uploadDirectory(store.client.api.file, folderName, files, { onProgress }),
  );
}

// 本地路径批量导入：Rust 直接读盘建暂存会话，再逐个 prepare 进入待导入状态。
async function importPaths(paths: string[]): Promise<void> {
  if (paths.length === 0) {
    return;
  }
  try {
    const result = await store.client.api.plugin.import.from_paths({ paths });
    for (const outcome of result.outcomes) {
      const path = typeof outcome.path === "string" ? outcome.path : "";
      if (!outcome.ok || outcome.staging_id === null || outcome.staging_id === undefined) {
        const reason =
          outcome.error_message ?? outcome.error_code ?? t("importPanel.missingOutcome");
        notice.value = `${basename(path)}: ${reason}`;
        continue;
      }
      const item = pushItem(createItem(basename(path), inferPathKind(path)));
      item.stagingId = outcome.staging_id;
      await prepareItem(item, outcome.staging_id);
    }
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 统一处理选择对话框的忙碌态、工作区校验与错误提示。
async function pickWithDialog(action: () => Promise<void>): Promise<void> {
  if (picking.value || ensureWorkspaceId() === null) {
    return;
  }
  picking.value = true;
  try {
    await action();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    picking.value = false;
  }
}

function pickZipPaths(): Promise<void> {
  return pickWithDialog(async () => {
    const result = await store.client.api.dialog.pick_files({
      title: t("importPanel.pickZip"),
      extensions: ["zip"],
    });
    await importPaths(result.paths);
  });
}

function pickHtmlPaths(): Promise<void> {
  return pickWithDialog(async () => {
    const result = await store.client.api.dialog.pick_files({
      title: t("importPanel.pickHtml"),
      extensions: ["html", "htm"],
    });
    await importPaths(result.paths);
  });
}

function pickFolderPath(): Promise<void> {
  return pickWithDialog(async () => {
    const result = await store.client.api.dialog.pick_directory({
      title: t("importPanel.pickFolder"),
    });
    if (result.path !== null) {
      await importPaths([result.path]);
    }
  });
}

async function handleDrop(event: DragEvent): Promise<void> {
  dragging.value = false;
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
      notice.value = t("importPanel.emptyDroppedFolder", { name: entry.folderName });
      continue;
    }
    enqueueDirectory(entry.folderName, entry.files);
  }
}

function onDrop(event: DragEvent): void {
  void handleDrop(event).catch((error: unknown) => {
    notice.value = errorMessage(error);
  });
}

// 剪贴板导入：由 Rust 读取系统剪贴板，文件/目录批量走本地路径导入，文本按 HTML 上传。
async function runClipboardImport(): Promise<void> {
  if (picking.value || ensureWorkspaceId() === null) {
    return;
  }
  picking.value = true;
  let content: { paths: string[]; text: string };
  try {
    content = await store.client.api.plugin.import.clipboard();
  } catch (error) {
    notice.value = t("importPanel.clipboardReadFailed", { message: errorMessage(error) });
    return;
  } finally {
    picking.value = false;
  }
  if (content.paths.length > 0) {
    await importPaths(content.paths);
    return;
  }
  if (content.text.trim().length === 0) {
    notice.value = t("importPanel.pasteHtml");
    return;
  }
  const file = new File([content.text], "clipboard.html", { type: "text/html" });
  enqueueUpload(t("importPanel.clipboardName"), "html", (onProgress) =>
    uploadSingleFile(store.client.api.file, file, "html", { onProgress }),
  );
}

// 把 HTML 候选的标题与插件名输入组装成提交覆盖项。
function buildOverride(item: UploadItem): ImportStagingOverride | null {
  if (item.kind !== "html" || item.stagingId === null) {
    return null;
  }
  const override: ImportStagingOverride = { staging_id: item.stagingId };
  const title = item.titleDraft.trim();
  const pluginName = item.pluginNameDraft.trim();
  if (title.length > 0) {
    override.title = title;
  }
  if (pluginName.length > 0) {
    override.plugin_name = pluginName;
  }
  return override;
}

// 提交若干暂存项到工作区 .cogx/plugins；单卡片克隆与批量导入共用同一流程。
async function commitItems(targets: UploadItem[]): Promise<void> {
  if (importing.value) {
    return;
  }
  const id = ensureWorkspaceId();
  if (id === null) {
    return;
  }
  const readyItems = targets.filter((item) => item.stage === "ready" && item.stagingId !== null);
  if (readyItems.length === 0) {
    return;
  }
  importing.value = true;
  for (const item of readyItems) {
    item.stage = "importing";
    item.progress = null;
    item.error = "";
  }
  try {
    const stagingIds = readyItems.map((item) => item.stagingId as string);
    const overrides: ImportStagingOverride[] = [];
    for (const item of readyItems) {
      const override = buildOverride(item);
      if (override !== null) {
        overrides.push(override);
      }
    }
    const params: {
      workspace_id: string;
      staging_ids: string[];
      overrides?: ImportStagingOverride[];
    } = { workspace_id: id, staging_ids: stagingIds };
    if (overrides.length > 0) {
      params.overrides = overrides;
    }
    const result = await store.client.api.plugin.import.commit(params);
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
    importing.value = false;
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  }
}

// 单张卡片一键复制到工作区 .cogx/plugins：无弹窗，直接提交该暂存会话。
async function cloneItemToWorkspace(item: UploadItem): Promise<void> {
  await commitItems([item]);
}

async function runBatchImport(): Promise<void> {
  await commitItems(items.value);
}

const disposeProgress = store.events.subscribe("import-progress", (_event, data) => {
  applyImportProgress(items.value, data);
});

onBeforeUnmount(() => {
  disposeProgress();
});
</script>

<template>
  <section
    class="cogx-import-panel flex flex-col gap-3 rounded border border-border bg-muted/50 p-3"
  >
    <div class="cogx-import-panel__header flex items-center justify-between gap-2">
      <h2 class="cogx-import-panel__title text-xs font-medium text-muted-foreground">
        {{ t("importPanel.title") }}
      </h2>
      <span class="cogx-import-panel__hint text-xs text-muted-foreground">
        {{ workspaceAvailable ? "" : t("importPanel.pickWorkspaceHint") }}
      </span>
      <Button
        v-if="readyCount > 1"
        size="xs"
        bem="cogx-import-panel__batch-import-button"
        :disabled="!workspaceAvailable || importing"
        @click="runBatchImport"
      >
        {{ importLabel }}
      </Button>
    </div>

    <div
      :class="dragging ? DROP_ZONE_ACTIVE : DROP_ZONE_BASE"
      class="cogx-import-panel__drop-zone flex min-h-36 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border bg-card/50 px-4 py-6 text-center"
      @dragover.prevent="dragging = true"
      @dragleave="dragging = false"
      @drop.prevent="onDrop"
    >
      <span class="cogx-import-panel__drop-title text-sm font-medium text-foreground">{{
        t("importPanel.dropLine")
      }}</span>
      <span class="cogx-import-panel__drop-formats text-xs text-muted-foreground">{{
        t("importPanel.dropFormats")
      }}</span>
      <span class="cogx-import-panel__drop-hint text-xs text-muted-foreground">{{
        t("importPanel.dropSub")
      }}</span>
    </div>

    <div class="cogx-import-panel__toolbar flex flex-wrap items-center gap-2">
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button variant="outline" size="sm" bem="cogx-import-panel__pick-button" class="bg-card">
            {{ t("importPanel.pickImportAction") }}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start">
          <DropdownMenuItem @select="pickZipPaths">{{ t("importPanel.pickZip") }}</DropdownMenuItem>
          <DropdownMenuItem @select="pickHtmlPaths">{{
            t("importPanel.pickHtml")
          }}</DropdownMenuItem>
          <DropdownMenuItem @select="pickFolderPath">{{
            t("importPanel.pickFolder")
          }}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Button
        variant="outline"
        size="sm"
        bem="cogx-import-panel__clipboard-button"
        class="bg-card"
        @click="runClipboardImport"
      >
        {{ t("importPanel.clipboardButton") }}
      </Button>
    </div>

    <Alert v-if="notice !== null" variant="destructive" class="px-2 py-1.5">
      <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
    </Alert>

    <div v-if="items.length > 0" class="cogx-import-panel__list flex flex-col gap-2">
      <Card
        v-for="item in items"
        :key="item.key"
        bem="cogx-import-panel__item-card"
        class="gap-0 rounded border border-border bg-muted/50 py-1.5 shadow-none"
      >
        <CardContent class="flex flex-col gap-0.5 px-2">
          <div class="cogx-import-panel__item-header flex items-center justify-between gap-2">
            <span class="cogx-import-panel__item-name truncate text-xs font-medium text-foreground">
              {{ item.displayName }}
            </span>
            <span
              class="cogx-import-panel__item-status shrink-0 text-xs"
              :class="stageTone(item)"
              >{{ stageText(item) }}</span
            >
          </div>

          <div
            v-if="isItemActive(item)"
            class="cogx-import-panel__progress mt-1 h-1.5 w-full overflow-hidden rounded bg-muted"
          >
            <div
              v-if="item.progress !== null"
              class="cogx-import-panel__progress-bar h-full bg-primary transition-all"
              :style="{ width: `${item.progress}%` }"
            ></div>
            <div
              v-else
              class="cogx-import-panel__progress-indeterminate h-full w-full animate-pulse bg-primary/60"
            ></div>
          </div>

          <p
            v-if="item.stage === 'ready' && readySummary(item) === null"
            class="cogx-import-panel__item-error text-xs text-destructive"
          >
            {{ t("importPanel.noCandidates") }}
          </p>
          <p
            v-else-if="item.stage === 'ready'"
            class="cogx-import-panel__item-summary text-xs text-muted-foreground"
          >
            {{ readySummary(item) }}
          </p>
          <div
            v-if="item.stage === 'ready' && item.candidates.length > 0"
            class="cogx-import-panel__candidates mt-1 flex flex-col gap-1.5"
          >
            <div class="cogx-import-panel__candidate-list flex flex-wrap gap-2">
              <div
                v-for="candidate in item.candidates"
                :key="`${candidate.resource_name}-${candidate.kind}`"
                class="cogx-import-panel__candidate flex items-center gap-2 rounded-md border border-border/60 bg-card px-2.5 py-1.5 text-xs"
              >
                <span class="cogx-import-panel__candidate-title font-medium text-foreground">{{
                  candidate.title ?? candidate.original_name
                }}</span>
                <span class="cogx-import-panel__candidate-name text-muted-foreground">{{
                  candidate.resource_name
                }}</span>
                <span class="cogx-import-panel__candidate-kind text-muted-foreground">{{
                  candidate.kind
                }}</span>
                <Button
                  variant="outline"
                  size="xs"
                  bem="cogx-import-panel__clone-button"
                  :disabled="importing"
                  @click="cloneItemToWorkspace(item)"
                >
                  {{ t("importPanel.cloneToWorkspace") }}
                </Button>
              </div>
            </div>
            <div
              v-if="item.kind === 'html'"
              class="cogx-import-panel__drafts flex flex-wrap items-center gap-2"
            >
              <Input
                v-model="item.titleDraft"
                class="h-7 w-52 rounded px-2 py-1 text-xs"
                :placeholder="t('importPanel.titlePlaceholder')"
              />
              <Input
                v-model="item.pluginNameDraft"
                class="h-7 w-52 rounded px-2 py-1 text-xs"
                :placeholder="t('importPanel.namePlaceholder')"
              />
            </div>
          </div>
          <p
            v-else-if="item.stage === 'done'"
            class="cogx-import-panel__item-done text-xs text-foreground"
          >
            {{ doneSummary(item) }}
          </p>
          <p
            v-else-if="item.stage === 'failed'"
            class="cogx-import-panel__item-failed text-xs text-destructive"
          >
            {{ item.error }}
          </p>
        </CardContent>
      </Card>
    </div>
  </section>
</template>
