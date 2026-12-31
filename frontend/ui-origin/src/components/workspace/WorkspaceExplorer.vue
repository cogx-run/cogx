<script setup lang="ts">
// 工作区文件列表：懒加载目录树，不隐藏点开头目录，点击文件交给 Rust 打开标签页。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { PhCaretRight, PhFile, PhFolder } from "@phosphor-icons/vue";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { WorkspaceFileEntry } from "@cogx/shared/types/WorkspaceFileEntry";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { Spinner } from "@src/components/ui/spinner";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";
import { ContextMenu, ContextMenuTrigger } from "@src/components/ui/context-menu";
import FileContextMenu from "@src/components/workspace/FileContextMenu.vue";
import { flattenExplorerRows } from "@src/components/workspace/explorer-rows";
import type { ExplorerRow } from "@src/components/workspace/explorer-rows";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  openersFor?: (path: string) => LauncherView[];
  directoryOpeners?: LauncherView[];
}>();
const emit = defineEmits<{
  "open-file": [path: string, name: string];
  "open-with": [path: string, launcherId: string];
  "open-system": [path: string];
  reveal: [path: string];
  "open-window": [path: string];
}>();
const { t } = useI18n();

// 取指定文件的已配置打开方式启动器。
function openersForRow(row: ExplorerRow): LauncherView[] {
  if (props.openersFor === undefined) {
    return [];
  }
  return props.openersFor(row.entry.path);
}

const entriesByDir = ref<{ [path: string]: WorkspaceFileEntry[] }>({});
const expanded = ref<{ [path: string]: boolean }>({});
const loadingDirs = ref<{ [path: string]: boolean }>({});
const truncatedDirs = ref<{ [path: string]: boolean }>({});
const rootEl = ref<HTMLElement | null>(null);
const rootLoading = ref(false);
const error = ref<string | null>(null);
// 创建文件弹窗状态：目标目录（空串表示工作区根）、输入的文件名、错误提示与提交中标记。
const createDialogOpen = ref(false);
const createDirectory = ref("");
const createName = ref("");
const createError = ref<string | null>(null);
const creating = ref(false);
// 刷新代数：refresh 递增后，旧请求返回时据此丢弃结果，避免把过期目录写回。
let generation = 0;

async function fetchDir(path: string): Promise<boolean> {
  if (loadingDirs.value[path] === true) {
    return false;
  }
  const requestGeneration = generation;
  loadingDirs.value = { ...loadingDirs.value, [path]: true };
  try {
    const result = await props.client.api.file.list({
      workspace_id: props.workspaceId,
      path,
    });
    if (requestGeneration !== generation) {
      return false;
    }
    entriesByDir.value = { ...entriesByDir.value, [path]: result.items };
    truncatedDirs.value = { ...truncatedDirs.value, [path]: result.truncated };
    error.value = null;
    return true;
  } catch (cause) {
    if (requestGeneration !== generation) {
      return false;
    }
    error.value = errorMessage(cause);
    return false;
  } finally {
    if (requestGeneration === generation) {
      const next = { ...loadingDirs.value };
      delete next[path];
      loadingDirs.value = next;
    }
  }
}

// 刷新目录树：保留当前展开项与旧列表，重新向 Rust 读取根目录与全部展开目录，返回后原子替换。
async function refresh(): Promise<void> {
  if (rootLoading.value) {
    return;
  }
  rootLoading.value = true;
  error.value = null;
  generation += 1;
  const requestGeneration = generation;
  const previousExpanded = Object.keys(expanded.value)
    .filter((path) => expanded.value[path] === true)
    .sort((left, right) => left.length - right.length);
  const paths = ["", ...previousExpanded];
  loadingDirs.value = {};
  try {
    const results = await Promise.all(
      paths.map(async (path) => {
        try {
          const result = await props.client.api.file.list({
            workspace_id: props.workspaceId,
            path,
          });
          return { path, result, error: null as unknown };
        } catch (cause) {
          return { path, result: null, error: cause };
        }
      }),
    );
    if (requestGeneration !== generation) {
      return;
    }
    const rootResult = results.find((item) => item.path === "");
    if (rootResult === undefined) {
      return;
    }
    if (rootResult.error !== null) {
      error.value = errorMessage(rootResult.error);
      return;
    }
    if (rootResult.result === null) {
      return;
    }
    const fetched = new Map<string, { entries: WorkspaceFileEntry[]; truncated: boolean }>();
    const failed = new Map<string, unknown>();
    for (const item of results) {
      if (item.path === "") {
        continue;
      }
      if (item.error !== null) {
        failed.set(item.path, item.error);
        continue;
      }
      if (item.result !== null) {
        fetched.set(item.path, {
          entries: item.result.items,
          truncated: item.result.truncated,
        });
      }
    }
    const nextEntries: { [path: string]: WorkspaceFileEntry[] } = {
      "": rootResult.result.items,
    };
    const nextTruncated: { [path: string]: boolean } = {
      "": rootResult.result.truncated,
    };
    const nextExpanded: { [path: string]: boolean } = {};
    for (const path of previousExpanded) {
      const parent = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
      const parentEntries = nextEntries[parent];
      if (parentEntries === undefined) {
        continue;
      }
      const exists = parentEntries.some((entry) => entry.path === path && entry.is_directory);
      if (!exists) {
        continue;
      }
      const fresh = fetched.get(path);
      if (fresh !== undefined) {
        nextExpanded[path] = true;
        nextEntries[path] = fresh.entries;
        nextTruncated[path] = fresh.truncated;
        continue;
      }
      const cached = entriesByDir.value[path];
      if (cached !== undefined) {
        nextExpanded[path] = true;
        nextEntries[path] = cached;
        const truncated = truncatedDirs.value[path];
        if (truncated !== undefined) {
          nextTruncated[path] = truncated;
        }
        if (failed.has(path)) {
          error.value = errorMessage(failed.get(path));
        }
      }
    }
    entriesByDir.value = nextEntries;
    truncatedDirs.value = nextTruncated;
    expanded.value = nextExpanded;
  } finally {
    if (requestGeneration === generation) {
      rootLoading.value = false;
    }
  }
}

async function toggleDir(entry: WorkspaceFileEntry): Promise<void> {
  if (expanded.value[entry.path] === true) {
    const next = { ...expanded.value };
    delete next[entry.path];
    expanded.value = next;
    return;
  }
  expanded.value = { ...expanded.value, [entry.path]: true };
  if (entriesByDir.value[entry.path] === undefined) {
    await fetchDir(entry.path);
  }
}

// 打开创建文件弹窗：目录行建在该目录内，文件行建在其所在目录（同级）。
function openCreateFile(row: ExplorerRow): void {
  const path = row.entry.path;
  if (row.entry.is_directory) {
    createDirectory.value = path;
  } else if (path.includes("/")) {
    createDirectory.value = path.slice(0, path.lastIndexOf("/"));
  } else {
    createDirectory.value = "";
  }
  createName.value = "";
  createError.value = null;
  createDialogOpen.value = true;
}

// 提交创建空文件：本地先拦截空名与分隔符，再由宿主校验路径并落盘；成功后刷新并展开所在目录。
async function submitCreateFile(): Promise<void> {
  if (creating.value) {
    return;
  }
  const name = createName.value.trim();
  if (name.length === 0) {
    createError.value = t("workspaceExplorer.createFileEmpty");
    return;
  }
  if (name === "." || name === ".." || name.includes("/") || name.includes("\\")) {
    createError.value = t("workspaceExplorer.createFileInvalid");
    return;
  }
  creating.value = true;
  createError.value = null;
  const directory = createDirectory.value;
  const path = directory === "" ? name : `${directory}/${name}`;
  try {
    await props.client.api.file.create({ workspace_id: props.workspaceId, path });
    createDialogOpen.value = false;
    if (directory !== "") {
      expanded.value = { ...expanded.value, [directory]: true };
    }
    await fetchDir(directory);
  } catch (cause) {
    createError.value = errorMessage(cause);
  } finally {
    creating.value = false;
  }
}

function onRowClick(row: ExplorerRow): void {
  if (row.entry.is_directory) {
    void toggleDir(row.entry);
    return;
  }
  emit("open-file", row.entry.path, row.entry.name);
}

const visibleRows = computed<ExplorerRow[]>(() =>
  flattenExplorerRows(entriesByDir.value, expanded.value, loadingDirs.value),
);

const hasTruncated = computed(() => {
  for (const truncated of Object.values(truncatedDirs.value)) {
    if (truncated) {
      return true;
    }
  }
  return false;
});

onMounted(() => {
  void refresh();
});

// 把键盘焦点移到资源管理器根节点，供应用内快捷键「聚焦文件列表」使用。
function focus(): void {
  rootEl.value?.focus();
}

defineExpose({ refresh, rootLoading, focus });
</script>

<template>
  <div
    ref="rootEl"
    class="cogx-workspace-explorer flex h-full min-h-0 flex-col outline-none"
    data-cogx-explorer
    tabindex="-1"
  >
    <p
      v-if="error !== null"
      class="cogx-workspace-explorer__error cogx-selectable px-2 py-1 text-xs text-destructive"
    >
      {{ error }}
    </p>
    <p
      v-if="visibleRows.length === 0 && !rootLoading"
      class="cogx-workspace-explorer__empty px-2 py-2 text-xs text-muted-foreground"
    >
      {{ t("workspaceExplorer.empty") }}
    </p>
    <div class="cogx-workspace-explorer__tree flex min-h-0 flex-1 flex-col overflow-y-auto py-1">
      <ContextMenu v-for="row in visibleRows" :key="row.entry.path">
        <ContextMenuTrigger as-child>
          <button
            type="button"
            class="cogx-workspace-explorer__row cogx-tree-row cogx-hover cogx-hover--subtle text-left text-sidebar-foreground"
            :style="{ paddingLeft: `${row.depth * 14 + 8}px` }"
            :title="row.entry.name"
            @click="onRowClick(row)"
          >
            <PhCaretRight
              v-if="row.entry.is_directory"
              class="cogx-workspace-explorer__row-caret cogx-tree-row__caret"
              :class="{ 'cogx-tree-row__caret--expanded': row.expanded }"
            />
            <span v-else class="cogx-workspace-explorer__row-spacer cogx-tree-row__spacer"></span>
            <component
              :is="row.entry.is_directory ? PhFolder : PhFile"
              class="cogx-workspace-explorer__row-icon cogx-tree-row__icon"
            />
            <span class="cogx-workspace-explorer__row-name cogx-tree-row__name">{{
              row.entry.name
            }}</span>
            <Spinner
              v-if="row.loading"
              class="cogx-workspace-explorer__row-spinner cogx-tree-row__spinner"
            />
          </button>
        </ContextMenuTrigger>
        <FileContextMenu
          v-if="!row.entry.is_directory"
          :openers="openersForRow(row)"
          show-preview
          @create-file="openCreateFile(row)"
          @open-preview="emit('open-file', row.entry.path, row.entry.name)"
          @open-with="(launcherId: string) => emit('open-with', row.entry.path, launcherId)"
          @open-system="emit('open-system', row.entry.path)"
          @reveal="emit('reveal', row.entry.path)"
          @open-window="emit('open-window', row.entry.path)"
        />
        <FileContextMenu
          v-else
          :openers="props.directoryOpeners ?? []"
          directory
          @create-file="openCreateFile(row)"
          @open-with="(launcherId: string) => emit('open-with', row.entry.path, launcherId)"
          @open-system="emit('open-system', row.entry.path)"
          @reveal="emit('reveal', row.entry.path)"
        />
      </ContextMenu>
    </div>
    <p
      v-if="hasTruncated"
      class="cogx-workspace-explorer__truncated px-2 py-1 text-xs text-muted-foreground"
    >
      {{ t("workspaceExplorer.truncated") }}
    </p>
    <Dialog
      :open="createDialogOpen"
      @update:open="
        (open: boolean) => {
          createDialogOpen = open;
          if (!open) {
            createError = null;
          }
        }
      "
    >
      <DialogContent class="cogx-workspace-explorer__create-dialog sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("workspaceExplorer.createFileTitle") }}</DialogTitle>
          <DialogDescription>
            {{
              t("workspaceExplorer.createFileDesc", {
                directory:
                  createDirectory === ""
                    ? t("workspaceExplorer.createFileRootDir")
                    : createDirectory,
              })
            }}
          </DialogDescription>
        </DialogHeader>
        <div class="cogx-workspace-explorer__create-field flex flex-col gap-1.5">
          <span class="text-xs text-muted-foreground">{{
            t("workspaceExplorer.createFileNameLabel")
          }}</span>
          <Input
            v-model="createName"
            class="cogx-workspace-explorer__create-input"
            :placeholder="t('workspaceExplorer.createFileNamePlaceholder')"
            :disabled="creating"
            @keyup.enter="submitCreateFile"
          />
          <p
            v-if="createError !== null"
            class="cogx-workspace-explorer__create-error text-xs text-destructive"
          >
            {{ createError }}
          </p>
        </div>
        <DialogFooter class="gap-2">
          <Button
            variant="outline"
            bem="cogx-workspace-explorer__create-cancel-button"
            :disabled="creating"
            @click="createDialogOpen = false"
          >
            {{ t("common.cancel") }}
          </Button>
          <Button
            bem="cogx-workspace-explorer__create-confirm-button"
            :loading="creating"
            @click="submitCreateFile"
          >
            {{ t("common.confirm") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
