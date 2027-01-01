<script setup lang="ts">
// 全局管理 → 源码备份：按插件与主题备份源码快照，表格展示并支持恢复快照与删除。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { BackupRestoreParams } from "@cogx/shared/types/BackupRestoreParams";
import type { BackupView } from "@cogx/shared/types/BackupView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { formatBytes, formatTime } from "@src/ui/format";
import { DEFAULT_PAGE_SIZE } from "@src/ui/pagination";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const PAGE_SIZE = DEFAULT_PAGE_SIZE;
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const backups = ref<BackupView[]>([]);
const loading = ref(false);
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
const pendingRestore = ref<BackupView | null>(null);
const deletingName = ref<string | null>(null);

const totalPages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)));

function workspaceName(workspaceId: string | null): string {
  if (workspaceId === null) {
    return t("globalBackups.scopeGlobal");
  }
  for (const workspace of workspaces.value) {
    if (workspace.workspace_id === workspaceId) {
      return workspace.name;
    }
  }
  return workspaceId;
}

function kindLabel(kind: BackupView["kind"]): string {
  return kind === "plugin" ? t("globalBackups.kindPlugin") : t("globalBackups.kindTheme");
}

function targetParams(backup: BackupView): Omit<BackupRestoreParams, "name"> {
  const target: Omit<BackupRestoreParams, "name"> = {
    kind: backup.kind,
    target_id: backup.target_id,
  };
  if (backup.workspace_id !== null) {
    target.workspace_id = backup.workspace_id;
  }
  return target;
}

async function load(targetPage: number): Promise<void> {
  loading.value = true;
  try {
    const result = await api.backup.list({ page: targetPage, page_size: PAGE_SIZE });
    backups.value = result.items;
    page.value = result.page;
    total.value = result.total;
    hasMore.value = result.has_more;
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    loading.value = false;
  }
}

async function refresh(): Promise<void> {
  await load(page.value);
}

const { setNotice, run } = usePageNotice(refresh);

function previousPage(): void {
  if (page.value <= 1 || loading.value) {
    return;
  }
  void load(page.value - 1);
}

function nextPage(): void {
  if (!hasMore.value || loading.value) {
    return;
  }
  void load(page.value + 1);
}

function askRestore(backup: BackupView): void {
  pendingRestore.value = backup;
}

async function confirmRestore(): Promise<void> {
  const backup = pendingRestore.value;
  pendingRestore.value = null;
  if (backup === null) {
    return;
  }
  await run(async () => {
    await api.backup.restore({ ...targetParams(backup), name: backup.name });
    setNotice(
      t("globalBackups.restored", {
        target: backup.target_id,
        version: backup.version,
      }),
    );
  });
}

async function deleteBackup(backup: BackupView): Promise<void> {
  if (deletingName.value !== null) {
    return;
  }
  deletingName.value = backup.name;
  try {
    await api.backup.delete({ ...targetParams(backup), name: backup.name });
    setNotice(t("globalBackups.deleted"));
    await refresh();
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    deletingName.value = null;
  }
}

useActivePage({
  domain: "global",
  menu: "backups",
  refresh,
  pushEvents: ["plugin.changed", "theme.changed"],
});
</script>

<template>
  <PageShell
    block="cogx-page-global-backups"
    :title="t('globalBackups.title')"
    :description="t('globalBackups.desc')"
  >
    <template #actions>
      <Button
        bem="cogx-page-global-backups__refresh-button"
        variant="outline"
        :loading="loading"
        @click="refresh"
      >
        {{ t("globalBackups.refresh") }}
      </Button>
    </template>
    <SectionCard block="cogx-page-global-backups__table-card">
      <div v-if="!loading && backups.length === 0" class="cogx-page-global-backups__empty">
        <EmptyState :title="t('globalBackups.empty')" />
      </div>
      <div v-else class="cogx-page-global-backups__table-wrap overflow-x-auto">
        <table class="cogx-page-global-backups__table w-full min-w-[760px] border-collapse text-xs">
          <thead class="cogx-page-global-backups__table-head">
            <tr class="border-b border-border text-left text-muted-foreground">
              <th class="px-2 py-2 font-medium">{{ t("globalBackups.colTarget") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalBackups.colVersion") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalBackups.colTime") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalBackups.colSize") }}</th>
              <th class="px-2 py-2 text-right font-medium">{{ t("globalBackups.colActions") }}</th>
            </tr>
          </thead>
          <tbody class="cogx-page-global-backups__table-body">
            <tr
              v-for="backup in backups"
              :key="`${backup.kind}:${backup.workspace_id ?? 'global'}:${backup.target_id}:${backup.name}`"
              class="border-b border-border/50 last:border-b-0"
            >
              <td class="px-2 py-2 align-top">
                <div class="cogx-page-global-backups__target flex flex-col gap-0.5">
                  <span class="flex items-center gap-1.5 font-medium text-foreground">
                    <Badge variant="outline">{{ kindLabel(backup.kind) }}</Badge>
                    <span class="truncate">{{ backup.target_id }}</span>
                  </span>
                  <span class="text-muted-foreground">{{
                    workspaceName(backup.workspace_id)
                  }}</span>
                </div>
              </td>
              <td class="px-2 py-2 align-top text-foreground">v{{ backup.version }}</td>
              <td class="px-2 py-2 align-top text-muted-foreground">
                {{ formatTime(backup.timestamp_ms) }}
              </td>
              <td class="px-2 py-2 align-top text-muted-foreground">
                {{ formatBytes(backup.size_bytes) }}
              </td>
              <td class="px-2 py-2 align-top">
                <div class="cogx-page-global-backups__actions flex justify-end gap-1.5">
                  <Button
                    variant="outline"
                    size="sm"
                    bem="cogx-page-global-backups__restore-button"
                    :disabled="deletingName !== null"
                    @click="askRestore(backup)"
                  >
                    {{ t("globalBackups.restore") }}
                  </Button>
                  <Button
                    variant="destructive"
                    size="sm"
                    bem="cogx-page-global-backups__delete-button"
                    :loading="deletingName === backup.name"
                    :disabled="deletingName !== null && deletingName !== backup.name"
                    @click="deleteBackup(backup)"
                  >
                    {{ t("globalBackups.delete") }}
                  </Button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div
        v-if="total > 0"
        class="cogx-page-global-backups__pagination mt-3 flex items-center justify-between gap-2"
      >
        <span class="cogx-page-global-backups__page-summary text-xs text-muted-foreground">
          {{ t("globalBackups.pageSummary", { page: page, pages: totalPages, total }) }}
        </span>
        <div class="flex items-center gap-1.5">
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-global-backups__prev-button"
            :disabled="page <= 1 || loading"
            @click="previousPage"
          >
            {{ t("globalBackups.prevPage") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-global-backups__next-button"
            :disabled="!hasMore || loading"
            @click="nextPage"
          >
            {{ t("globalBackups.nextPage") }}
          </Button>
        </div>
      </div>
    </SectionCard>
    <ConfirmDialog
      :open="pendingRestore !== null"
      :title="t('globalBackups.restoreDialogTitle')"
      :description="
        pendingRestore !== null
          ? t('globalBackups.restoreDialogDesc', {
              target: pendingRestore.target_id,
              version: pendingRestore.version,
              time: formatTime(pendingRestore.timestamp_ms),
            })
          : ''
      "
      :confirm-text="t('globalBackups.restore')"
      :cancel-text="t('common.cancel')"
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingRestore = null;
          }
        }
      "
      @confirm="confirmRestore"
    />
  </PageShell>
</template>
