<script setup lang="ts">
// 工作区 → 工作区回收站：软删除文件列表、原路复原、彻底删除与清空。

import { onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { TrashEntryView } from "@shared/types/TrashEntryView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@host-api/error";
import { formatBytes, formatTime } from "@src/ui/format";

const { t } = useI18n();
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
    const result = await api.trash.list(workspaceId);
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
  void run(
    () => api.trash.restore(workspaceId, entry.trash_name),
    t("workspaceTrash.restoredNotice", { path: entry.original_path }),
  );
}

function purge(entry: TrashEntryView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspaceTrash.confirmPurge", { path: entry.original_path }))) {
    return;
  }
  void run(
    () => api.trash.purge(workspaceId, entry.trash_name),
    t("workspaceTrash.purgedNotice", { path: entry.original_path }),
  );
}

function empty(): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || entries.value.length === 0) {
    return;
  }
  if (!window.confirm(t("workspaceTrash.confirmEmpty", { size: formatBytes(sizeBytes.value) }))) {
    return;
  }
  void run(async () => {
    const removed = await api.trash.empty(workspaceId);
    notice.value = t("workspaceTrash.emptiedNotice", { count: removed });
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
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspaceTrash.title") }}</h2>
        <p class="text-xs text-slate-500">{{ t("workspaceTrash.desc") }}</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <span
          class="text-[11px]"
          :class="sizeBytes >= warnBytes && warnBytes > 0 ? 'text-amber-600' : 'text-slate-500'"
        >
          {{ t("workspaceTrash.usage", { size: formatBytes(sizeBytes) }) }}
        </span>
        <button
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50 disabled:opacity-50"
          :disabled="entries.length === 0"
          @click="empty"
        >
          {{ t("workspaceTrash.emptyAll") }}
        </button>
      </div>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspaceTrash.loading") }}</p>
    <p v-else-if="entries.length === 0" class="text-xs text-slate-400">
      {{ t("workspaceTrash.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="entry in entries"
        :key="entry.trash_name"
        class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="min-w-0">
          <p class="truncate text-xs font-medium text-slate-900">{{ entry.original_path }}</p>
          <p class="truncate text-[11px] text-slate-500">
            {{
              t("workspaceTrash.entryMeta", {
                kind: entry.is_directory
                  ? t("workspaceTrash.kindDirectory")
                  : t("workspaceTrash.kindFile"),
                size: formatBytes(entry.size_bytes),
                time: formatTime(entry.deleted_at),
                name: entry.trash_name,
              })
            }}
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="restore(entry)"
          >
            {{ t("workspaceTrash.restore") }}
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="purge(entry)"
          >
            {{ t("workspaceTrash.purge") }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
