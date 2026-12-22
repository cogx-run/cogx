<script setup lang="ts">
// 工作区 → 数据管理：占用指标、插件数据重置与残留数据清理。

import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginDataView } from "@shared/types/PluginDataView";
import type { PluginView } from "@shared/types/PluginView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@host-api/error";
import { formatBytes, formatTime } from "@src/ui/format";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, domain, activeMenu } = store;

const dataReport = ref<WorkspaceDataView | null>(null);
const residualReport = ref<ResidualReportView | null>(null);
const plugins = ref<PluginView[]>([]);
const notice = ref<string | null>(null);
const loading = ref(false);

// 判断插件是否为 Weblet：只有 Weblet 才有独立站点数据可清。
function isWeblet(pluginId: string): boolean {
  for (const plugin of plugins.value) {
    if (plugin.plugin_id === pluginId) {
      return plugin.is_weblet;
    }
  }
  return false;
}

async function clearSiteData(pluginId: string, title: string): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspaceData.confirmClearSiteData", { title }))) {
    return;
  }
  await run(async () => {
    const cleared = await api.pluginClearSiteData(workspaceId, pluginId);
    notice.value = t(
      cleared ? "workspaceData.clearSiteDataNotice" : "workspaceData.clearSiteDataUnavailable",
      {
        title,
      },
    );
  });
}

function phaseText(phase: string): string {
  if (phase === "token_ready") {
    return t("phase.token_ready");
  }
  if (phase === "cogx_api_ready") {
    return t("phase.cogx_api_ready");
  }
  if (phase === "page_ready") {
    return t("phase.page_ready");
  }
  return phase;
}

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    dataReport.value = null;
    residualReport.value = null;
    return;
  }
  loading.value = true;
  try {
    const [report, residuals, list] = await Promise.all([
      api.workspaceDataReport(workspaceId),
      api.workspaceResidualList(workspaceId),
      api.pluginList(workspaceId),
    ]);
    dataReport.value = report;
    residualReport.value = residuals;
    plugins.value = list;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<void>, message?: string): Promise<void> {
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

function resetPluginData(plugin: PluginDataView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (
    !window.confirm(
      t("workspaceData.confirmResetData", {
        title: plugin.title,
        size: formatBytes(plugin.data_bytes),
      }),
    )
  ) {
    return;
  }
  void run(async () => {
    const result = await api.workspaceCleanup(workspaceId, "storage", plugin.plugin_id);
    notice.value = t("workspaceData.resetDataNotice", {
      title: plugin.title,
      size: formatBytes(result.freed_bytes),
    });
  });
}

function resetConfig(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspaceData.confirmResetConfig", { id: pluginId }))) {
    return;
  }
  void run(async () => {
    const result = await api.workspaceCleanup(workspaceId, "config", pluginId);
    notice.value = t("workspaceData.resetConfigNotice", { size: formatBytes(result.freed_bytes) });
  });
}

function deleteStorage(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspaceData.confirmDeleteStorage", { id: pluginId }))) {
    return;
  }
  void run(async () => {
    const result = await api.workspaceCleanup(workspaceId, "storage", pluginId);
    notice.value = t("workspaceData.deleteStorageNotice", {
      size: formatBytes(result.freed_bytes),
    });
  });
}

function clearAuth(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspaceData.confirmClearAuth", { id: pluginId }))) {
    return;
  }
  void run(async () => {
    const result = await api.workspaceCleanup(workspaceId, "auth", pluginId);
    notice.value = t("workspaceData.clearAuthNotice", { size: formatBytes(result.freed_bytes) });
  });
}

function cleanupAll(): void {
  const workspaceId = selectedWorkspaceId.value;
  const report = residualReport.value;
  if (workspaceId === null || report === null || report.entries.length === 0) {
    return;
  }
  if (
    !window.confirm(
      t("workspaceData.confirmCleanupAll", {
        size: formatBytes(report.total_bytes),
        count: report.entries.length,
      }),
    )
  ) {
    return;
  }
  void run(async () => {
    const result = await api.workspaceCleanup(workspaceId, "all");
    notice.value = t("workspaceData.cleanupAllNotice", {
      count: result.plugin_count,
      size: formatBytes(result.freed_bytes),
    });
  });
}

const listener = (event: string): void => {
  if (event === "plugins-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "data") {
    void refresh();
  }
});

onMounted(() => {
  store.pushListeners.add(listener);
  void refresh();
});

onBeforeUnmount(() => {
  store.pushListeners.delete(listener);
});
</script>

<template>
  <section class="flex flex-col gap-4 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspaceData.title") }}</h2>
        <p class="text-xs text-slate-500">{{ t("workspaceData.desc") }}</p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        :disabled="loading"
        @click="refresh"
      >
        {{ loading ? t("workspaceData.collecting") : t("workspaceData.refresh") }}
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>

    <div
      class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
    >
      <div class="flex flex-col gap-0.5 text-xs text-slate-700">
        <span v-if="dataReport !== null" class="font-medium">
          {{
            t("workspaceData.summary", {
              code: formatBytes(dataReport.total_code_bytes),
              data: formatBytes(dataReport.total_data_bytes),
              count: dataReport.plugins.length,
            })
          }}
        </span>
        <span v-else class="text-slate-500">{{ t("workspaceData.noUsage") }}</span>
        <span v-if="dataReport !== null" class="text-[11px] text-slate-500">
          {{
            t("workspaceData.selfMemory", {
              memory:
                dataReport.cogx_memory_bytes === null
                  ? "—"
                  : formatBytes(dataReport.cogx_memory_bytes),
              time: formatTime(dataReport.collected_at),
            })
          }}
        </span>
      </div>
    </div>

    <p v-if="dataReport !== null && dataReport.plugins.length === 0" class="text-xs text-slate-400">
      {{ t("workspaceData.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="plugin in dataReport?.plugins ?? []"
        :key="plugin.plugin_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="min-w-0">
            <p class="truncate text-xs font-medium text-slate-900">{{ plugin.title }}</p>
            <p class="truncate text-[10px] text-slate-500">{{ plugin.plugin_id }}</p>
          </div>
          <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600">
            {{ t("workspaceData.quota", { size: formatBytes(plugin.quota_bytes) }) }}
          </span>
        </div>
        <div class="grid grid-cols-1 gap-1 text-[11px] text-slate-600 sm:grid-cols-2">
          <span>{{ t("workspaceData.codeBytes", { size: formatBytes(plugin.code_bytes) }) }}</span>
          <span>{{ t("workspaceData.dataBytes", { size: formatBytes(plugin.data_bytes) }) }}</span>
          <span>{{
            t("workspaceData.lastWrite", { time: formatTime(plugin.last_write_at) })
          }}</span>
          <span>
            {{
              t("workspaceData.memoryLabel", {
                value:
                  plugin.memory_bytes === null
                    ? t("workspaceData.memoryUnavailable")
                    : formatBytes(plugin.memory_bytes),
              })
            }}
          </span>
        </div>
        <div v-if="plugin.startup_phases.length > 0" class="flex flex-wrap items-center gap-1">
          <span class="text-[10px] text-slate-500">{{ t("workspaceData.recentStartup") }}</span>
          <span
            v-for="phase in plugin.startup_phases"
            :key="phase.phase"
            class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-700"
          >
            {{ phaseText(phase.phase) }} {{ phase.elapsed_ms }} ms
          </span>
        </div>
        <p v-else class="text-[10px] text-slate-500">{{ t("workspaceData.noStartup") }}</p>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="resetPluginData(plugin)"
          >
            {{ t("workspaceData.resetData") }}
          </button>
          <button
            v-if="isWeblet(plugin.plugin_id)"
            type="button"
            class="rounded border border-amber-300 bg-white px-2 py-1 text-xs text-amber-700 hover:bg-amber-50"
            @click="clearSiteData(plugin.plugin_id, plugin.title)"
          >
            {{ t("workspaceData.clearSiteData") }}
          </button>
        </div>
      </div>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 pt-3">
      <div>
        <h3 class="text-xs font-semibold text-slate-900">{{ t("workspaceData.residualTitle") }}</h3>
        <p v-if="residualReport !== null" class="text-[11px] text-slate-500">
          {{
            t("workspaceData.residualSummary", {
              size: formatBytes(residualReport.total_bytes),
              count: residualReport.entries.length,
            })
          }}
        </p>
      </div>
      <button
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50 disabled:opacity-50"
        :disabled="residualReport === null || residualReport.entries.length === 0"
        @click="cleanupAll"
      >
        {{ t("workspaceData.cleanupAll") }}
      </button>
    </div>
    <p
      v-if="residualReport !== null && residualReport.entries.length === 0"
      class="text-xs text-slate-400"
    >
      {{ t("workspaceData.residualEmpty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="entry in residualReport?.entries ?? []"
        :key="entry.plugin_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs font-medium text-slate-900">{{ entry.plugin_id }}</span>
            <span
              v-if="!entry.has_code"
              class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
            >
              {{ t("workspaceData.tagPendingInstall") }}
            </span>
            <span
              v-if="entry.has_storage"
              class="rounded bg-sky-100 px-1.5 py-0.5 text-[10px] text-sky-700"
            >
              {{ t("workspaceData.tagData") }}
            </span>
            <span
              v-if="entry.has_auth"
              class="rounded bg-purple-100 px-1.5 py-0.5 text-[10px] text-purple-700"
            >
              {{ t("workspaceData.tagAuth") }}
            </span>
            <span
              v-if="entry.has_config"
              class="rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] text-emerald-700"
            >
              {{ t("workspaceData.tagConfig") }}
            </span>
            <span
              v-if="entry.has_backups"
              class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600"
            >
              {{ t("workspaceData.tagBackups") }}
            </span>
          </div>
          <span class="text-[11px] text-slate-500">{{
            t("workspaceData.residualTotal", { size: formatBytes(entry.size_bytes) })
          }}</span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-if="entry.has_config"
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="resetConfig(entry.plugin_id)"
          >
            {{ t("workspaceData.resetConfig") }}
          </button>
          <button
            v-if="entry.has_storage"
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="deleteStorage(entry.plugin_id)"
          >
            {{ t("workspaceData.deleteData") }}
          </button>
          <button
            v-if="entry.has_auth"
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="clearAuth(entry.plugin_id)"
          >
            {{ t("workspaceData.clearAuth") }}
          </button>
          <button
            v-if="isWeblet(entry.plugin_id)"
            type="button"
            class="rounded border border-amber-300 bg-white px-2 py-1 text-xs text-amber-700 hover:bg-amber-50"
            @click="clearSiteData(entry.plugin_id, entry.plugin_id)"
          >
            {{ t("workspaceData.clearSiteData") }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
