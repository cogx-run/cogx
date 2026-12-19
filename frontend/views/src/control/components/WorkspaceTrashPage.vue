<script setup lang="ts">
// 工作区 → 工作区回收站：软删除文件列表、原路复原、彻底删除与清空。

import { onMounted, ref, watch } from "vue";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import { formatBytes, formatTime } from "@src/ui/format";

const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, domain, activeMenu } = store;

const entries = ref<TrashEntryView[]>([]);
const sizeBytes = ref(0);
const warnBytes = ref(0);
const notice = ref<string | null>(null);
const loading = ref(false);

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    entries.value = [];
    sizeBytes.value = 0;
    return;
  }
  loading.value = true;
  try {
    const result = await api.listTrash(workspaceId);
    entries.value = result.entries;
    sizeBytes.value = result.size_bytes;
    warnBytes.value = result.warn_bytes;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<unknown>, message?: string): Promise<void> {
  notice.value = null;
  try {
    await operation();
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function restore(entry: TrashEntryView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.restoreTrash(workspaceId, entry.trash_name), `已复原 ${entry.original_path}`);
}

function purge(entry: TrashEntryView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(`确定彻底删除“${entry.original_path}”吗？不可恢复。`)) {
    return;
  }
  void run(
    () => api.purgeTrash(workspaceId, entry.trash_name),
    `已彻底删除 ${entry.original_path}`,
  );
}

function empty(): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || entries.value.length === 0) {
    return;
  }
  if (!window.confirm(`确定清空回收站吗？将永久删除 ${formatBytes(sizeBytes.value)}。`)) {
    return;
  }
  void run(async () => {
    const removed = await api.emptyTrash(workspaceId);
    notice.value = `已清空回收站，删除 ${removed} 项`;
  });
}

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "trash") {
    void refresh();
  }
});

onMounted(() => {
  void refresh();
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">工作区回收站</h2>
        <p class="text-xs text-slate-500">
          显示软删除的文件、原路径与占用；复原按原路径搬回，不覆盖同名文件。
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <span
          class="text-[11px]"
          :class="sizeBytes >= warnBytes && warnBytes > 0 ? 'text-amber-600' : 'text-slate-500'"
        >
          回收站占用 {{ formatBytes(sizeBytes) }}
        </span>
        <button
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50 disabled:opacity-50"
          :disabled="entries.length === 0"
          @click="empty"
        >
          清空回收站
        </button>
      </div>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">正在加载…</p>
    <p v-else-if="entries.length === 0" class="text-xs text-slate-400">回收站是空的。</p>
    <div class="flex flex-col gap-2">
      <div
        v-for="entry in entries"
        :key="entry.trash_name"
        class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="min-w-0">
          <p class="truncate text-xs font-medium text-slate-900">{{ entry.original_path }}</p>
          <p class="truncate text-[11px] text-slate-500">
            {{ entry.is_directory ? "目录" : "文件" }} · {{ formatBytes(entry.size_bytes) }} ·
            删除于 {{ formatTime(entry.deleted_at) }} · {{ entry.trash_name }}
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="restore(entry)"
          >
            原路复原
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="purge(entry)"
          >
            彻底删除
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
