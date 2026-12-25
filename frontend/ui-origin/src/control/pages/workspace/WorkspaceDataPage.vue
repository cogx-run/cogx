<script setup lang="ts">
// 工作区 → 数据管理：占用指标、插件数据重置与残留数据清理。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PermissionRecordView } from "@cogx/shared/types/PermissionRecordView";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { ResidualReportView } from "@cogx/shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@cogx/shared/types/WorkspaceDataView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import DataUsageCard from "@src/control/pages/workspace/DataUsageCard.vue";
import ResidualEntryCard from "@src/control/pages/workspace/ResidualEntryCard.vue";
import { formatBytes, formatTime } from "@src/ui/format";
import { buildPluginModel } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId } = store;

const dataReport = ref<WorkspaceDataView | null>(null);
const residualReport = ref<ResidualReportView | null>(null);
const plugins = ref<PluginViewModel[]>([]);
const quotaMap = ref<Map<string, number>>(new Map());
const loading = ref(false);

// 数据卡片展示行：把占用指标与前端组合的插件标题、配额与 Weblet 判断拼在一起。
interface UsageRow {
  usage: PluginUsageView;
  title: string;
  quotaBytes: number;
  isWeblet: boolean;
}

const usageRows = computed<UsageRow[]>(() => {
  if (dataReport.value === null) {
    return [];
  }
  const modelMap = new Map<string, PluginViewModel>();
  for (const model of plugins.value) {
    modelMap.set(model.plugin_id, model);
  }
  const rows: UsageRow[] = [];
  for (const usage of dataReport.value.plugins) {
    const model = modelMap.get(usage.plugin_id);
    const quotaMb = quotaMap.value.get(usage.plugin_id) ?? 1024;
    rows.push({
      usage,
      title: model?.title ?? usage.plugin_id,
      quotaBytes: quotaMb * 1024 * 1024,
      isWeblet: model?.is_weblet ?? false,
    });
  }
  rows.sort((left, right) => {
    if (right.usage.data_bytes !== left.usage.data_bytes) {
      return right.usage.data_bytes - left.usage.data_bytes;
    }
    if (right.usage.code_bytes !== left.usage.code_bytes) {
      return right.usage.code_bytes - left.usage.code_bytes;
    }
    return left.usage.plugin_id.localeCompare(right.usage.plugin_id);
  });
  return rows;
});

const residualTotalBytes = computed(() => {
  if (residualReport.value === null) {
    return 0;
  }
  let total = 0;
  for (const entry of residualReport.value.entries) {
    total += entry.size_bytes;
  }
  for (const item of residualReport.value.theme_backups) {
    total += item.size_bytes;
  }
  return total;
});

function isWeblet(pluginId: string): boolean {
  for (const model of plugins.value) {
    if (model.plugin_id === pluginId) {
      return model.is_weblet;
    }
  }
  return false;
}

const totalCodeBytes = computed(() => {
  if (dataReport.value === null) {
    return 0;
  }
  return dataReport.value.plugins.reduce((sum, item) => sum + item.code_bytes, 0);
});

const totalDataBytes = computed(() => {
  if (dataReport.value === null) {
    return 0;
  }
  return dataReport.value.plugins.reduce((sum, item) => sum + item.data_bytes, 0);
});

const residualCount = computed(() => {
  if (residualReport.value === null) {
    return 0;
  }
  return residualReport.value.entries.length + residualReport.value.theme_backups.length;
});

interface PendingConfirm {
  title: string;
  description: string;
  action: () => Promise<void>;
}
const pendingConfirm = ref<PendingConfirm | null>(null);

function askConfirm(title: string, description: string, action: () => Promise<void>): void {
  pendingConfirm.value = { title, description, action };
}

function confirmPending(): void {
  const pending = pendingConfirm.value;
  pendingConfirm.value = null;
  if (pending !== null) {
    void run(pending.action);
  }
}

function clearSiteData(pluginId: string, title: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  askConfirm(
    t("workspaceData.clearSiteData"),
    t("workspaceData.confirmClearSiteData", { title }),
    async () => {
      const result = await api.data.clear_site_data({
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      const cleared = result.cleared;
      notice.value = t(
        cleared ? "workspaceData.clearSiteDataNotice" : "workspaceData.clearSiteDataUnavailable",
        {
          title,
        },
      );
    },
  );
}

async function refresh(recordUsage = false): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    dataReport.value = null;
    residualReport.value = null;
    plugins.value = [];
    return;
  }
  loading.value = true;
  try {
    const reportParams = recordUsage
      ? { workspace_id: workspaceId, record_usage: true }
      : { workspace_id: workspaceId };
    const [report, residuals, list, permissions] = await Promise.all([
      api.data.report(reportParams),
      api.data.residuals({ workspace_id: workspaceId }),
      api.plugin.list({ workspace_id: workspaceId }),
      api.permission.list({ workspace_id: workspaceId }),
    ]);
    dataReport.value = report.report;
    residualReport.value = residuals.report;
    const usageMap = new Map<string, PluginUsageView>();
    for (const item of report.report.plugins) {
      usageMap.set(item.plugin_id, item);
    }
    const permissionMap = new Map<string, PermissionRecordView>();
    const quotas = new Map<string, number>();
    for (const item of permissions.records) {
      permissionMap.set(item.plugin_id, item);
      quotas.set(item.plugin_id, item.record.quota_mb);
    }
    quotaMap.value = quotas;
    const models: PluginViewModel[] = [];
    for (const plugin of list.plugins) {
      models.push(
        buildPluginModel(plugin, {
          permission: permissionMap.get(plugin.plugin_id)?.record ?? null,
          usage: usageMap.get(plugin.plugin_id) ?? null,
        }),
      );
    }
    plugins.value = models;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

const { notice, run } = usePageNotice(refresh);

function resetPluginData(row: UsageRow): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  askConfirm(
    t("workspaceData.resetData"),
    t("workspaceData.confirmResetData", {
      title: row.title,
      size: formatBytes(row.usage.data_bytes),
    }),
    async () => {
      const result = await api.data.cleanup({
        workspace_id: workspaceId,
        target: "storage",
        plugin_id: row.usage.plugin_id,
      });
      notice.value = t("workspaceData.resetDataNotice", {
        title: row.title,
        size: formatBytes(result.freed_bytes),
      });
    },
  );
}

function resetConfig(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  askConfirm(
    t("workspaceData.resetConfig"),
    t("workspaceData.confirmResetConfig", { id: pluginId }),
    async () => {
      const result = await api.data.cleanup({
        workspace_id: workspaceId,
        target: "config",
        plugin_id: pluginId,
      });
      notice.value = t("workspaceData.resetConfigNotice", {
        size: formatBytes(result.freed_bytes),
      });
    },
  );
}

function deleteStorage(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  askConfirm(
    t("workspaceData.deleteData"),
    t("workspaceData.confirmDeleteStorage", { id: pluginId }),
    async () => {
      const result = await api.data.cleanup({
        workspace_id: workspaceId,
        target: "storage",
        plugin_id: pluginId,
      });
      notice.value = t("workspaceData.deleteStorageNotice", {
        size: formatBytes(result.freed_bytes),
      });
    },
  );
}

function clearAuth(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  askConfirm(
    t("workspaceData.clearAuth"),
    t("workspaceData.confirmClearAuth", { id: pluginId }),
    async () => {
      const result = await api.data.cleanup({
        workspace_id: workspaceId,
        target: "auth",
        plugin_id: pluginId,
      });
      notice.value = t("workspaceData.clearAuthNotice", { size: formatBytes(result.freed_bytes) });
    },
  );
}

function cleanupAll(): void {
  const workspaceId = selectedWorkspaceId.value;
  const report = residualReport.value;
  if (workspaceId === null || report === null || residualCount.value === 0) {
    return;
  }
  askConfirm(
    t("workspaceData.cleanupAll"),
    t("workspaceData.confirmCleanupAll", {
      size: formatBytes(residualTotalBytes.value),
      count: residualCount.value,
    }),
    async () => {
      const result = await api.data.cleanup({ workspace_id: workspaceId, target: "all" });
      notice.value = t("workspaceData.cleanupAllNotice", {
        count: result.plugin_count + result.theme_backup_count,
        size: formatBytes(result.freed_bytes),
      });
    },
  );
}

useActivePage({
  domain: "workspace",
  menu: "data",
  refresh: () => refresh(false),
  pushEvents: ["plugins-changed"],
});
</script>

<template>
  <PageShell :title="t('workspaceData.title')" :description="t('workspaceData.desc')">
    <template #actions>
      <Button variant="outline" :disabled="loading" @click="refresh(true)">
        {{ loading ? t("workspaceData.collecting") : t("workspaceData.refresh") }}
      </Button>
    </template>
    <p v-if="notice !== null" class="text-sm text-muted-foreground">{{ notice }}</p>

    <div
      class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-card p-4"
    >
      <div class="flex flex-col gap-0.5 text-xs text-foreground">
        <span v-if="dataReport !== null" class="font-medium">
          {{
            t("workspaceData.summary", {
              code: formatBytes(totalCodeBytes),
              data: formatBytes(totalDataBytes),
              count: dataReport.plugins.length,
            })
          }}
        </span>
        <span v-else class="text-muted-foreground">{{ t("workspaceData.noUsage") }}</span>
        <span v-if="dataReport !== null" class="text-xs text-muted-foreground">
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

    <p v-if="dataReport !== null && usageRows.length === 0" class="text-xs text-muted-foreground">
      {{ t("workspaceData.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <DataUsageCard
        v-for="row in usageRows"
        :key="row.usage.plugin_id"
        :usage="row.usage"
        :title="row.title"
        :quota-bytes="row.quotaBytes"
        :is-weblet="row.isWeblet"
        @reset-data="resetPluginData(row)"
        @clear-site-data="clearSiteData(row.usage.plugin_id, row.title)"
      />
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-3">
      <div>
        <h3 class="text-xs font-semibold text-foreground">
          {{ t("workspaceData.residualTitle") }}
        </h3>
        <p v-if="residualReport !== null" class="text-xs text-muted-foreground">
          {{
            t("workspaceData.residualSummary", {
              size: formatBytes(residualTotalBytes),
              count: residualCount,
            })
          }}
        </p>
      </div>
      <Button
        variant="destructive"
        :disabled="residualReport === null || residualCount === 0"
        @click="cleanupAll"
      >
        {{ t("workspaceData.cleanupAll") }}
      </Button>
    </div>
    <div class="flex flex-col gap-2">
      <ResidualEntryCard
        v-for="entry in residualReport?.entries ?? []"
        :key="entry.plugin_id"
        :entry="entry"
        :is-weblet="isWeblet(entry.plugin_id)"
        @reset-config="resetConfig(entry.plugin_id)"
        @delete-storage="deleteStorage(entry.plugin_id)"
        @clear-auth="clearAuth(entry.plugin_id)"
      />
      <div
        v-for="item in residualReport?.theme_backups ?? []"
        :key="`theme:${item.theme_id}`"
        class="flex items-center justify-between rounded-lg border border-border bg-muted/30 px-3 py-2 text-xs text-muted-foreground"
      >
        <span>
          {{
            t("workspaceData.residualThemeBackup", {
              theme: item.theme_id,
              count: item.backup_count,
              size: formatBytes(item.size_bytes),
            })
          }}
        </span>
      </div>
    </div>
    <ConfirmDialog
      :open="pendingConfirm !== null"
      :title="pendingConfirm?.title ?? ''"
      :description="pendingConfirm?.description ?? ''"
      :confirm-text="pendingConfirm?.title ?? ''"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingConfirm = null;
          }
        }
      "
      @confirm="confirmPending"
    />
  </PageShell>
</template>
