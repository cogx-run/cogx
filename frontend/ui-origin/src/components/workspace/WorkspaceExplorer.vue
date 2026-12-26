<script setup lang="ts">
// 工作区资源管理器：懒加载目录树，不隐藏点开头目录，点击文件交给主窗打开预览标签。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { PhArrowClockwise, PhCaretRight, PhFile, PhFolder } from "@phosphor-icons/vue";
import type { WorkspaceFileEntry } from "@cogx/shared/types/WorkspaceFileEntry";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import { Spinner } from "@src/components/ui/spinner";

const props = defineProps<{ client: HostClient }>();
const emit = defineEmits<{ "open-file": [path: string, name: string] }>();
const { t } = useI18n();

/// 目录树扁平化后的单行：条目、缩进层级、展开态与加载态。
interface ExplorerRow {
  entry: WorkspaceFileEntry;
  depth: number;
  expanded: boolean;
  loading: boolean;
}

const entriesByDir = ref<{ [path: string]: WorkspaceFileEntry[] }>({});
const expanded = ref<{ [path: string]: boolean }>({});
const loadingDirs = ref<{ [path: string]: boolean }>({});
const rootLoading = ref(false);
const error = ref<string | null>(null);

async function fetchDir(path: string): Promise<boolean> {
  if (loadingDirs.value[path] === true) {
    return false;
  }
  loadingDirs.value = { ...loadingDirs.value, [path]: true };
  try {
    const result = await props.client.api.workspace.files.list({ path });
    entriesByDir.value = { ...entriesByDir.value, [path]: result.entries };
    error.value = null;
    return true;
  } catch (cause) {
    error.value = errorMessage(cause);
    return false;
  } finally {
    const next = { ...loadingDirs.value };
    delete next[path];
    loadingDirs.value = next;
  }
}

async function refresh(): Promise<void> {
  if (rootLoading.value) {
    return;
  }
  rootLoading.value = true;
  entriesByDir.value = {};
  expanded.value = {};
  error.value = null;
  await fetchDir("");
  rootLoading.value = false;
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

const visibleRows = computed<ExplorerRow[]>(() => {
  const rows: ExplorerRow[] = [];
  function walk(dirPath: string, depth: number): void {
    const entries = entriesByDir.value[dirPath];
    if (entries === undefined) {
      return;
    }
    for (const entry of entries) {
      const isExpanded = expanded.value[entry.path] === true;
      rows.push({
        entry,
        depth,
        expanded: isExpanded,
        loading: loadingDirs.value[entry.path] === true,
      });
      if (entry.is_directory && isExpanded) {
        walk(entry.path, depth + 1);
      }
    }
  }
  walk("", 0);
  return rows;
});

onMounted(() => {
  void refresh();
});
</script>

<template>
  <div class="flex min-h-0 flex-col">
    <div class="flex items-center justify-between gap-2 px-2 py-1">
      <span class="text-xs font-medium text-muted-foreground">
        {{ t("workspaceExplorer.title") }}
      </span>
      <Button
        variant="ghost"
        size="icon"
        class="size-6"
        :disabled="rootLoading"
        :aria-label="t('workspaceExplorer.refresh')"
        :title="t('workspaceExplorer.refresh')"
        @click="refresh"
      >
        <PhArrowClockwise class="size-3.5" :class="{ 'animate-spin': rootLoading }" />
      </Button>
    </div>
    <p v-if="error !== null" class="cogx-selectable px-2 py-1 text-xs text-destructive">
      {{ error }}
    </p>
    <p
      v-if="visibleRows.length === 0 && !rootLoading"
      class="px-2 py-2 text-xs text-muted-foreground"
    >
      {{ t("workspaceExplorer.empty") }}
    </p>
    <div class="flex flex-col pb-2">
      <button
        v-for="row in visibleRows"
        :key="row.entry.path"
        type="button"
        class="flex h-7 w-full items-center gap-1.5 rounded-md pr-2 text-left text-xs text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
        :style="{ paddingLeft: `${row.depth * 14 + 8}px` }"
        :title="row.entry.name"
        @click="onRowClick(row)"
      >
        <PhCaretRight
          v-if="row.entry.is_directory"
          class="size-3 shrink-0 transition-transform"
          :class="{ 'rotate-90': row.expanded }"
        />
        <span v-else class="w-3 shrink-0"></span>
        <component
          :is="row.entry.is_directory ? PhFolder : PhFile"
          class="size-3.5 shrink-0 text-muted-foreground"
        />
        <span class="truncate">{{ row.entry.name }}</span>
        <Spinner v-if="row.loading" class="ml-auto size-3" />
      </button>
    </div>
  </div>
</template>
