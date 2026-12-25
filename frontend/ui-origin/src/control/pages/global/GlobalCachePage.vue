<script setup lang="ts">
// 全局管理 → 缓存管理：导入会话状态、二次导入、按会话清理与清空缓存。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { ImportHistoryView } from "@cogx/shared/types/ImportHistoryView";
import type { ImportSessionView } from "@cogx/shared/types/ImportSessionView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";
import { formatBytes, formatTime } from "@src/ui/format";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const report = ref<CacheListView | null>(null);
const notice = ref<string | null>(null);
const targetWorkspaceId = ref("");

const openWorkspaces = computed(() => workspaces.value.filter((item) => item.open));
const totalBytes = computed(() => {
  if (report.value === null) {
    return 0;
  }
  return report.value.sessions.reduce((sum, session) => sum + session.dir_bytes, 0);
});

// 把会话状态码映射为当前语言的状态文案。
function sessionStatusText(status: string): string {
  switch (status) {
    case "uploading":
      return t("globalCache.statusUploading");
    case "uploaded":
      return t("globalCache.statusUploaded");
    case "extracting":
      return t("globalCache.statusExtracting");
    case "extracted":
      return t("globalCache.statusExtracted");
    case "interrupted":
      return t("globalCache.statusInterrupted");
    case "failed":
      return t("globalCache.statusFailed");
    case "imported":
      return t("globalCache.statusImported");
    case "import_failed":
      return t("globalCache.statusImportFailed");
    case "corrupted":
      return t("globalCache.statusCorrupted");
    default:
      return status;
  }
}

function canReimport(session: ImportSessionView): boolean {
  return (
    session.status === "imported" ||
    session.status === "extracted" ||
    session.status === "import_failed" ||
    session.status === "uploaded"
  );
}

// 把一条导入历史里的插件与主题最终名合并成展示列表。
function historyNames(history: ImportHistoryView): string[] {
  const names: string[] = [];
  for (const plugin of history.plugins) {
    names.push(plugin.plugin_name);
  }
  for (const theme of history.themes) {
    names.push(theme.theme_name);
  }
  return names;
}

async function loadCache(): Promise<void> {
  try {
    const loaded = await api.cache.list();
    report.value = {
      ...loaded,
      sessions: [...loaded.sessions].sort((left, right) => {
        if (right.updated_at !== left.updated_at) {
          return right.updated_at - left.updated_at;
        }
        return left.staging_id.localeCompare(right.staging_id);
      }),
    };
    notice.value = null;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function reimport(session: ImportSessionView): Promise<void> {
  if (targetWorkspaceId.value.length === 0) {
    notice.value = t("globalCache.pickWorkspace");
    return;
  }
  try {
    await api.plugin.import.prepare({ staging_id: session.staging_id });
    const result = await api.plugin.import.commit({
      workspace_id: targetWorkspaceId.value,
      staging_ids: [session.staging_id],
    });
    const outcome = result.outcomes[0];
    if (outcome === undefined || !outcome.ok) {
      notice.value = outcome?.error_message ?? t("globalCache.importFailed");
      return;
    }
    const names = [
      ...outcome.plugins.map((item) => item.plugin_name),
      ...outcome.themes.map((item) => item.theme_name),
    ];
    notice.value = t("globalCache.importedTo", {
      workspace: targetWorkspaceId.value,
      names: names.join(t("common.listSeparator")),
    });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function cleanSession(session: ImportSessionView): Promise<void> {
  if (
    !window.confirm(
      t("globalCache.confirmCleanSession", {
        name: session.source_name,
        size: formatBytes(session.dir_bytes),
      }),
    )
  ) {
    return;
  }
  try {
    const result = await api.cache.clean({ staging_ids: [session.staging_id], clear_all: false });
    notice.value = t("globalCache.cleanedSession", { size: formatBytes(result.freed_bytes) });
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function clearAll(): Promise<void> {
  if (report.value === null) {
    await loadCache();
  }
  const total = totalBytes.value;
  if (!window.confirm(t("globalCache.confirmClearAll", { size: formatBytes(total) }))) {
    return;
  }
  try {
    const result = await api.cache.clean({ clear_all: true });
    notice.value = t("globalCache.clearedAll", { size: formatBytes(result.freed_bytes) });
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

watch(openWorkspaces, (list) => {
  if (!list.some((item) => item.workspace_id === targetWorkspaceId.value)) {
    targetWorkspaceId.value = list[0]?.workspace_id ?? "";
  }
});

onMounted(() => {
  targetWorkspaceId.value = openWorkspaces.value[0]?.workspace_id ?? "";
});

useActivePage({ domain: "global", menu: "cache", refresh: loadCache });
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("globalCache.title") }}</h2>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex min-w-0 flex-col gap-0.5">
        <span v-if="report !== null" class="text-xs font-medium text-slate-800">
          {{
            t("globalCache.total", {
              size: formatBytes(totalBytes),
              sessions: report.sessions.length,
            })
          }}
        </span>
        <span v-else class="text-xs text-slate-500">{{ t("globalCache.unread") }}</span>
        <span v-if="report !== null" class="break-all text-[11px] text-slate-500">{{
          report.cache_root
        }}</span>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <select
          v-model="targetWorkspaceId"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
        >
          <option v-if="openWorkspaces.length === 0" value="">
            {{ t("globalCache.noOpenWorkspace") }}
          </option>
          <option
            v-for="item in openWorkspaces"
            :key="item.workspace_id"
            :value="item.workspace_id"
          >
            {{ t("globalCache.importTo", { name: item.name, id: item.workspace_id }) }}
          </option>
        </select>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="loadCache"
        >
          {{ t("globalCache.refresh") }}
        </button>
        <button
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
          @click="clearAll"
        >
          {{ t("globalCache.clearAll") }}
        </button>
      </div>
    </div>
    <p v-if="report !== null && report.sessions.length === 0" class="text-xs text-slate-400">
      {{ t("globalCache.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="session in report?.sessions ?? []"
        :key="session.staging_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="truncate text-xs font-medium text-slate-800">{{
              session.source_name
            }}</span>
            <span class="text-[10px] text-slate-500">
              {{ session.kind }} · {{ session.staging_id }} · {{ formatBytes(session.dir_bytes) }} ·
              {{ t("globalCache.updated", { time: formatTime(session.updated_at) }) }}
            </span>
          </div>
          <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600">
            {{ sessionStatusText(session.status) }}
          </span>
        </div>
        <p v-if="session.error" class="break-all text-[11px] text-rose-600">{{ session.error }}</p>
        <div
          v-if="session.imports.length > 0"
          class="flex flex-col gap-0.5 text-[10px] text-slate-500"
        >
          <span>{{ t("globalCache.history") }}</span>
          <span v-for="(history, index) in session.imports" :key="index">
            {{ history.workspace_id }} · {{ formatTime(history.imported_at) }} ·
            {{ historyNames(history).join(t("common.listSeparator")) }}
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-if="canReimport(session)"
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="reimport(session)"
          >
            {{
              session.status === "imported" ? t("globalCache.reimport") : t("globalCache.import")
            }}
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="cleanSession(session)"
          >
            {{ t("globalCache.cleanSession") }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
