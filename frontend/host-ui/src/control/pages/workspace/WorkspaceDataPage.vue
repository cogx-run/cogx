<script setup lang="ts">
// 工作区 → 数据管理：占用指标、插件数据重置与残留数据清理。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginDataView } from "@cogx/shared/types/PluginDataView";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { ResidualReportView } from "@cogx/shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@cogx/shared/types/WorkspaceDataView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/host-api/error";
import DataUsageCard from "@src/control/pages/workspace/DataUsageCard.vue";
import ResidualEntryCard from "@src/control/pages/workspace/ResidualEntryCard.vue";
import { formatBytes, formatTime } from "@src/ui/format";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId } = store;

const dataReport = ref<WorkspaceDataView | null>(null);
const residualReport = ref<ResidualReportView | null>(null);
const plugins = ref<PluginView[]>([]);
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
    const cleared = await api.data.clearSiteData(workspaceId, pluginId);
    notice.value = t(
      cleared ? "workspaceData.clearSiteDataNotice" : "workspaceData.clearSiteDataUnavailable",
      {
        title,
      },
    );
  });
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
      api.data.report(workspaceId),
      api.data.residuals(workspaceId),
      api.plugin.list(workspaceId),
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

const { notice, run } = usePageNotice(refresh);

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
    const result = await api.data.cleanup(workspaceId, "storage", plugin.plugin_id);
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
    const result = await api.data.cleanup(workspaceId, "config", pluginId);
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
    const result = await api.data.cleanup(workspaceId, "storage", pluginId);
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
    const result = await api.data.cleanup(workspaceId, "auth", pluginId);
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
    const result = await api.data.cleanup(workspaceId, "all");
    notice.value = t("workspaceData.cleanupAllNotice", {
      count: result.plugin_count,
      size: formatBytes(result.freed_bytes),
    });
  });
}

useActivePage({
  domain: "workspace",
  menu: "data",
  refresh,
  pushEvents: ["plugins-changed"],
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
      <DataUsageCard
        v-for="plugin in dataReport?.plugins ?? []"
        :key="plugin.plugin_id"
        :plugin="plugin"
        :is-weblet="isWeblet(plugin.plugin_id)"
        @reset-data="resetPluginData(plugin)"
        @clear-site-data="clearSiteData(plugin.plugin_id, plugin.title)"
      />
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
      <ResidualEntryCard
        v-for="entry in residualReport?.entries ?? []"
        :key="entry.plugin_id"
        :entry="entry"
        :is-weblet="isWeblet(entry.plugin_id)"
        @reset-config="resetConfig(entry.plugin_id)"
        @delete-storage="deleteStorage(entry.plugin_id)"
        @clear-auth="clearAuth(entry.plugin_id)"
        @clear-site-data="clearSiteData(entry.plugin_id, entry.plugin_id)"
      />
    </div>
  </section>
</template>
