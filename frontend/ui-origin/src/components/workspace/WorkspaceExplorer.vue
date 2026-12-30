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
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@src/components/ui/context-menu";
import FileContextMenu from "@src/components/workspace/FileContextMenu.vue";
import { flattenExplorerRows } from "@src/components/workspace/explorer-rows";
import type { ExplorerRow } from "@src/components/workspace/explorer-rows";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  openersFor?: (path: string) => LauncherView[];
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
const rootLoading = ref(false);
const error = ref<string | null>(null);
// 刷新代数：refresh 递增后，旧请求返回时据此丢弃结果，避免把过期目录写回。
let generation = 0;

async function fetchDir(path: string): Promise<boolean> {
  if (loadingDirs.value[path] === true) {
    return false;
  }
  const requestGeneration = generation;
  loadingDirs.value = { ...loadingDirs.value, [path]: true };
  try {
    const result = await props.client.api.workspace.files.list({
      workspace_id: props.workspaceId,
      path,
    });
    if (requestGeneration !== generation) {
      return false;
    }
    entriesByDir.value = { ...entriesByDir.value, [path]: result.entries };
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
          const result = await props.client.api.workspace.files.list({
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
          entries: item.result.entries,
          truncated: item.result.truncated,
        });
      }
    }
    const nextEntries: { [path: string]: WorkspaceFileEntry[] } = {
      "": rootResult.result.entries,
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

defineExpose({ refresh, rootLoading });
</script>

<template>
  <div class="cogx-workspace-explorer flex h-full min-h-0 flex-col" data-cogx-explorer>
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
          @open-preview="emit('open-file', row.entry.path, row.entry.name)"
          @open-with="(launcherId: string) => emit('open-with', row.entry.path, launcherId)"
          @open-system="emit('open-system', row.entry.path)"
          @reveal="emit('reveal', row.entry.path)"
          @open-window="emit('open-window', row.entry.path)"
        />
        <ContextMenuContent v-else bem="cogx-workspace-explorer__dir-menu">
          <ContextMenuItem @select="emit('open-system', row.entry.path)">
            {{ t("fileMenu.openSystem") }}
          </ContextMenuItem>
          <ContextMenuItem @select="emit('reveal', row.entry.path)">
            {{ t("fileMenu.openFolder") }}
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    </div>
    <p
      v-if="hasTruncated"
      class="cogx-workspace-explorer__truncated px-2 py-1 text-xs text-muted-foreground"
    >
      {{ t("workspaceExplorer.truncated") }}
    </p>
  </div>
</template>
