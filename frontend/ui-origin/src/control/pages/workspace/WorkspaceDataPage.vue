<script setup lang="ts">
// 工作区 → 数据管理：数据表格（详情查看打开插件详情窗口）、占用汇总与残留数据清理。

import { pluginShortName } from "@src/ui/display-name";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import type { ResidualReportView } from "@cogx/shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@cogx/shared/types/WorkspaceDataView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Item } from "@src/components/ui/item";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import ResidualEntryCard from "@src/control/pages/workspace/ResidualEntryCard.vue";
import { formatBytes, formatTime } from "@src/ui/format";
import { pluginIconUrl } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, plugins } = store;

const dataReport = ref<WorkspaceDataView | null>(null);
const residualReport = ref<ResidualReportView | null>(null);
const loading = ref(false);

// 数据表格行：占用指标与插件标题、图标、配额拼在一起。
interface UsageRow {
  usage: PluginUsageView;
  title: string;
  iconUrl: string | null;
  quotaBytes: number;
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
    rows.push({
      usage,
      title: model?.title ?? pluginShortName(usage.plugin_id),
      iconUrl: model !== undefined ? pluginIconUrl(model) : null,
      quotaBytes: (model?.quota_mb ?? 1024) * 1024 * 1024,
    });
  }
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

// Weblet 标识集合：残留列表逐项判断时直接查表，避免重复线性扫描。
const webletIds = computed<Set<string>>(() => {
  const ids = new Set<string>();
  for (const model of plugins.value) {
    if (model.is_weblet) {
      ids.add(model.plugin_id);
    }
  }
  return ids;
});

function isWeblet(pluginId: string): boolean {
  return webletIds.value.has(pluginId);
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

async function refresh(recordUsage = false): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || selectedWorkspace.value?.open !== true) {
    dataReport.value = null;
    residualReport.value = null;
    return;
  }
  loading.value = true;
  try {
    const reportParams = recordUsage
      ? { workspace_id: workspaceId, record_usage: true }
      : { workspace_id: workspaceId };
    const [report, residuals] = await Promise.all([
      api.data.report(reportParams),
      api.data.residuals({ workspace_id: workspaceId, page_size: 200 }),
    ]);
    dataReport.value = report;
    residualReport.value = {
      workspace_id: workspaceId,
      entries: residuals.items,
      theme_backups: residuals.theme_backups,
      collected_at: residuals.collected_at,
    };
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

const { notice, run } = usePageNotice(refresh);

// 详情查看：打开该插件的独立详情窗口，数据清理操作在详情窗口内完成。
function openPluginDetail(row: UsageRow): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void api.view
    .open_detail({
      workspace_id: workspaceId,
      kind: "plugin",
      target_id: row.usage.plugin_id,
      title: row.title,
    })
    .catch((error: unknown) => {
      notice.value = errorMessage(error);
    });
}

// 清除残留 Weblet 的站点数据：二次确认后调用站点数据清理接口。
function clearSiteData(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  askConfirm(
    t("workspaceData.clearSiteData"),
    t("workspaceData.confirmClearSiteData", { title: pluginId }),
    async () => {
      const result = await api.data.clear_site_data({
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
      if (!result.cleared) {
        notice.value = t("workspaceData.clearSiteDataUnavailable", { title: pluginId });
      }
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
      await api.data.cleanup({
        workspace_id: workspaceId,
        target: "config",
        plugin_id: pluginId,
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
      await api.data.cleanup({
        workspace_id: workspaceId,
        target: "storage",
        plugin_id: pluginId,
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
      await api.data.cleanup({
        workspace_id: workspaceId,
        target: "auth",
        plugin_id: pluginId,
      });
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
      await api.data.cleanup({ workspace_id: workspaceId, target: "all" });
    },
  );
}

useActivePage({
  domain: "workspace",
  menu: "data",
  refresh: () => refresh(false),
  pushEvents: ["plugin.changed"],
});
</script>

<template>
  <PageShell
    block="cogx-page-workspace-data"
    :title="t('workspaceData.title')"
    :description="t('workspaceData.desc')"
  >
    <template #actions>
      <Button
        variant="outline"
        bem="cogx-page-workspace-data__refresh-button"
        :loading="loading"
        @click="refresh(true)"
      >
        {{ t("workspaceData.refresh") }}
      </Button>
    </template>

    <Card bem="cogx-page-workspace-data__summary-card" class="gap-0 py-4">
      <CardContent class="flex flex-wrap items-center justify-between gap-2 px-4">
        <div
          class="cogx-page-workspace-data__summary flex flex-col gap-0.5 text-xs text-foreground"
        >
          <span
            v-if="dataReport !== null"
            class="cogx-page-workspace-data__summary-text font-medium"
          >
            {{
              t("workspaceData.summary", {
                code: formatBytes(totalCodeBytes),
                data: formatBytes(totalDataBytes),
                count: dataReport.plugins.length,
              })
            }}
          </span>
          <span v-else class="cogx-page-workspace-data__summary-empty text-muted-foreground">
            {{ t("workspaceData.noUsage") }}
          </span>
        </div>
      </CardContent>
    </Card>

    <SectionCard
      block="cogx-page-workspace-data__table-card"
      :title="t('workspaceData.tableTitle')"
      :description="t('workspaceData.tableDesc')"
    >
      <p
        v-if="dataReport !== null && usageRows.length === 0"
        class="cogx-page-workspace-data__empty text-xs text-muted-foreground"
      >
        {{ t("workspaceData.empty") }}
      </p>
      <div v-else class="cogx-page-workspace-data__table-wrap overflow-x-auto">
        <table class="cogx-page-workspace-data__table w-full min-w-[720px] border-collapse text-xs">
          <thead class="cogx-page-workspace-data__table-head">
            <tr class="border-b border-border text-left text-muted-foreground">
              <th class="px-2 py-2 font-medium">{{ t("workspaceData.colPlugin") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("workspaceData.colCode") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("workspaceData.colData") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("workspaceData.colQuota") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("workspaceData.colLastWrite") }}</th>
              <th class="px-2 py-2 text-right font-medium">{{ t("workspaceData.colActions") }}</th>
            </tr>
          </thead>
          <tbody class="cogx-page-workspace-data__table-body">
            <tr
              v-for="row in usageRows"
              :key="row.usage.plugin_id"
              class="border-b border-border/50 last:border-b-0"
            >
              <td class="px-2 py-2 align-middle">
                <div class="cogx-page-workspace-data__plugin flex min-w-0 items-center gap-2">
                  <PluginAvatar
                    :icon-url="row.iconUrl"
                    :title="row.title"
                    :seed="row.usage.plugin_id"
                    size="sm"
                  />
                  <div class="cogx-page-workspace-data__plugin-body flex min-w-0 flex-col gap-0.5">
                    <span
                      class="cogx-page-workspace-data__plugin-title truncate font-medium text-foreground"
                    >
                      {{ row.title }}
                    </span>
                    <span
                      class="cogx-page-workspace-data__plugin-id cogx-selectable truncate text-muted-foreground"
                    >
                      {{ pluginShortName(row.usage.plugin_id) }}
                    </span>
                  </div>
                </div>
              </td>
              <td class="px-2 py-2 align-middle text-muted-foreground">
                {{ formatBytes(row.usage.code_bytes) }}
              </td>
              <td class="px-2 py-2 align-middle text-muted-foreground">
                {{ formatBytes(row.usage.data_bytes) }}
              </td>
              <td class="px-2 py-2 align-middle text-muted-foreground">
                {{ formatBytes(row.quotaBytes) }}
              </td>
              <td class="px-2 py-2 align-middle text-muted-foreground">
                {{ formatTime(row.usage.last_write_at) }}
              </td>
              <td class="px-2 py-2 align-middle">
                <div class="cogx-page-workspace-data__actions flex justify-end">
                  <Button
                    variant="outline"
                    size="sm"
                    bem="cogx-page-workspace-data__detail-button"
                    @click="openPluginDetail(row)"
                  >
                    {{ t("workspaceData.detailAction") }}
                  </Button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </SectionCard>

    <div
      class="cogx-page-workspace-data__residual-header flex flex-wrap items-center justify-between gap-2 border-t border-border pt-3"
    >
      <div class="cogx-page-workspace-data__residual-heading">
        <h3 class="cogx-page-workspace-data__residual-title text-xs font-semibold text-foreground">
          {{ t("workspaceData.residualTitle") }}
        </h3>
        <p
          v-if="residualReport !== null"
          class="cogx-page-workspace-data__residual-summary text-xs text-muted-foreground"
        >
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
        bem="cogx-page-workspace-data__cleanup-all-button"
        :disabled="residualReport === null || residualCount === 0"
        @click="cleanupAll"
      >
        {{ t("workspaceData.cleanupAll") }}
      </Button>
    </div>
    <div class="cogx-page-workspace-data__residual-list flex flex-col gap-2">
      <ResidualEntryCard
        v-for="entry in residualReport?.entries ?? []"
        :key="entry.plugin_id"
        :entry="entry"
        :is-weblet="isWeblet(entry.plugin_id)"
        @reset-config="resetConfig(entry.plugin_id)"
        @delete-storage="deleteStorage(entry.plugin_id)"
        @clear-auth="clearAuth(entry.plugin_id)"
        @clear-site-data="clearSiteData(entry.plugin_id)"
      />
      <Item
        v-for="item in residualReport?.theme_backups ?? []"
        :key="`theme:${item.theme_id}`"
        variant="muted"
        size="sm"
        bem="cogx-page-workspace-data__theme-backup"
        class="justify-between gap-2 text-xs text-muted-foreground"
      >
        <span class="cogx-page-workspace-data__theme-backup-text">
          {{
            t("workspaceData.residualThemeBackup", {
              theme: item.theme_id,
              count: item.backup_count,
              size: formatBytes(item.size_bytes),
            })
          }}
        </span>
      </Item>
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
