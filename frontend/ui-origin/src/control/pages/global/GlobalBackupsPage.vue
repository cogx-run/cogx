<script setup lang="ts">
// 全局管理 → 备份：按类别、工作区与目标分组展示插件与主题快照，支持一键回退与按条数/天数清理。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { BackupKind } from "@cogx/shared/types/BackupKind";
import type { BackupCleanupParams } from "@cogx/shared/types/BackupCleanupParams";
import type { BackupRestoreParams } from "@cogx/shared/types/BackupRestoreParams";
import type { BackupView } from "@cogx/shared/types/BackupView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { formatBytes, formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import { Item } from "@src/components/ui/item";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

interface BackupGroup {
  key: string;
  kind: BackupKind;
  workspaceId: string | null;
  workspaceName: string;
  targetId: string;
  inUse: boolean;
  backups: BackupView[];
}

type PendingAction =
  | { kind: "restore"; group: BackupGroup; backup: BackupView }
  | {
      kind: "cleanup";
      group: BackupGroup;
      options: Pick<BackupCleanupParams, "keep_count" | "older_than_days">;
    };

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const PAGE_SIZE = 30;
const backups = ref<BackupView[]>([]);
const loading = ref(false);
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
const keepCounts = ref<{ [key: string]: string }>({});
const olderDays = ref<{ [key: string]: string }>({});
const pendingAction = ref<PendingAction | null>(null);

// 取工作区展示名；全局主题备份返回“全局”。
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

// 备份类别展示文案。
function kindLabel(kind: BackupKind): string {
  if (kind === "plugin") {
    return t("globalBackups.kindPlugin");
  }
  return t("globalBackups.kindTheme");
}

// 组装回退与清理使用的目标对象；全局主题备份省略 workspace_id。
function targetOf(group: BackupGroup): Omit<BackupRestoreParams, "name"> {
  const target: Omit<BackupRestoreParams, "name"> = {
    kind: group.kind,
    target_id: group.targetId,
  };
  if (group.workspaceId !== null) {
    target.workspace_id = group.workspaceId;
  }
  return target;
}

const groups = computed<BackupGroup[]>(() => {
  const result: BackupGroup[] = [];
  const indexByKey: { [key: string]: number } = {};
  for (const backup of backups.value) {
    const scope = backup.workspace_id ?? "global";
    const key = `${backup.kind}:${scope}:${backup.target_id}`;
    const existing = indexByKey[key];
    if (existing === undefined) {
      indexByKey[key] = result.length;
      result.push({
        key,
        kind: backup.kind,
        workspaceId: backup.workspace_id,
        workspaceName: workspaceName(backup.workspace_id),
        targetId: backup.target_id,
        inUse: backup.in_use,
        backups: [backup],
      });
      continue;
    }
    result[existing]?.backups.push(backup);
  }
  return result;
});

// 加载备份快照：reset 为 true 时重载第一页，否则追加下一页；筛选、排序与分页均在 Rust 端完成。
async function load(reset: boolean): Promise<void> {
  if (loading.value && !reset) {
    return;
  }
  loading.value = true;
  try {
    const targetPage = reset ? 1 : page.value + 1;
    const result = await api.backup.list({ page: targetPage, page_size: PAGE_SIZE });
    backups.value = reset ? result.backups : [...backups.value, ...result.backups];
    page.value = result.page;
    total.value = result.total;
    hasMore.value = result.has_more;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function refresh(): Promise<void> {
  await load(true);
}

const { notice, run } = usePageNotice(refresh);

function setKeepCount(key: string, value: string): void {
  keepCounts.value = { ...keepCounts.value, [key]: value };
}

function setOlderDays(key: string, value: string): void {
  olderDays.value = { ...olderDays.value, [key]: value };
}

// 解析正整数输入；空串、非法值与非正数返回 null。
function parsePositiveInt(text: string): number | null {
  const value = Number.parseInt(text, 10);
  if (!Number.isFinite(value) || value <= 0) {
    return null;
  }
  return value;
}

function askRestore(group: BackupGroup, backup: BackupView): void {
  if (backup.in_use) {
    return;
  }
  pendingAction.value = { kind: "restore", group, backup };
}

async function restore(group: BackupGroup, backup: BackupView): Promise<void> {
  await run(async () => {
    await api.backup.restore({ ...targetOf(group), name: backup.name });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  });
}

async function cleanup(
  group: BackupGroup,
  options: Pick<BackupCleanupParams, "keep_count" | "older_than_days">,
): Promise<void> {
  await run(async () => {
    await api.backup.cleanup({ ...targetOf(group), ...options });
  });
}

function cleanupByKeepCount(group: BackupGroup): void {
  const text = keepCounts.value[group.key] ?? "5";
  const count = parsePositiveInt(text);
  if (count === null) {
    notice.value = t("globalBackups.invalidCount");
    return;
  }
  pendingAction.value = { kind: "cleanup", group, options: { keep_count: count } };
}

function cleanupByDays(group: BackupGroup): void {
  const text = olderDays.value[group.key] ?? "30";
  const days = parsePositiveInt(text);
  if (days === null) {
    notice.value = t("globalBackups.invalidCount");
    return;
  }
  pendingAction.value = { kind: "cleanup", group, options: { older_than_days: days } };
}

const confirmDescription = computed(() => {
  const action = pendingAction.value;
  if (action === null) {
    return "";
  }
  if (action.kind === "restore") {
    return t("globalBackups.confirmRestore", {
      target: action.group.targetId,
      version: action.backup.version,
      time: formatTime(action.backup.timestamp_ms),
    });
  }
  if (action.options.keep_count !== undefined) {
    return t("globalBackups.confirmCleanupKeep", {
      target: action.group.targetId,
      count: action.options.keep_count,
    });
  }
  return t("globalBackups.confirmCleanupDays", {
    target: action.group.targetId,
    days: action.options.older_than_days ?? 0,
  });
});

function confirmPending(): void {
  const action = pendingAction.value;
  pendingAction.value = null;
  if (action === null) {
    return;
  }
  if (action.kind === "restore") {
    void restore(action.group, action.backup);
    return;
  }
  void cleanup(action.group, action.options);
}

useActivePage({
  domain: "global",
  menu: "backups",
  refresh,
  pushEvents: ["plugins-changed", "theme-changed"],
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
    <div v-if="!loading && groups.length === 0" class="cogx-page-global-backups__empty">
      <EmptyState :title="t('globalBackups.empty')" />
    </div>
    <div class="cogx-page-global-backups__group-list flex flex-col gap-3">
      <SectionCard
        v-for="group in groups"
        :key="group.key"
        block="cogx-page-global-backups__group-card"
      >
        <div
          class="cogx-page-global-backups__group-header flex flex-wrap items-start justify-between gap-2"
        >
          <div class="cogx-page-global-backups__group-info min-w-0">
            <p
              class="cogx-page-global-backups__group-title truncate text-sm font-medium text-foreground"
            >
              {{ group.targetId }}
            </p>
            <p class="cogx-page-global-backups__group-meta truncate text-xs text-muted-foreground">
              {{ kindLabel(group.kind) }} · {{ group.workspaceName }}
            </p>
          </div>
          <Badge v-if="group.inUse" variant="destructive">{{ t("globalBackups.tagInUse") }}</Badge>
        </div>
        <div class="cogx-page-global-backups__backup-list flex flex-col gap-2">
          <Item
            v-for="backup in group.backups"
            :key="backup.name"
            bem="cogx-page-global-backups__backup-item"
            variant="muted"
            size="sm"
            class="justify-between gap-2"
          >
            <div class="cogx-page-global-backups__backup-meta flex min-w-0 flex-col gap-0.5">
              <span class="cogx-page-global-backups__backup-version text-sm text-foreground">
                v{{ backup.version }} · {{ formatTime(backup.timestamp_ms) }}
              </span>
              <span
                class="cogx-page-global-backups__backup-detail truncate text-xs text-muted-foreground"
              >
                {{ backup.name }} · {{ formatBytes(backup.size_bytes) }}
              </span>
            </div>
            <Button
              bem="cogx-page-global-backups__restore-button"
              variant="outline"
              size="sm"
              :disabled="backup.in_use"
              :title="backup.in_use ? t('globalBackups.restoreDisabledInUse') : undefined"
              @click="askRestore(group, backup)"
            >
              {{ t("globalBackups.restore") }}
            </Button>
          </Item>
        </div>
        <div
          class="cogx-page-global-backups__cleanup flex flex-wrap items-center gap-3 border-t border-border pt-3"
        >
          <div
            class="cogx-page-global-backups__cleanup-keep flex items-center gap-2 text-xs text-muted-foreground"
          >
            <span class="cogx-page-global-backups__keep-label">{{
              t("globalBackups.keepLabel")
            }}</span>
            <Input
              type="number"
              min="1"
              class="h-8 w-20"
              :model-value="keepCounts[group.key] ?? '5'"
              @update:model-value="setKeepCount(group.key, String($event))"
            />
            <Button
              bem="cogx-page-global-backups__cleanup-keep-button"
              variant="outline"
              size="sm"
              @click="cleanupByKeepCount(group)"
            >
              {{ t("globalBackups.cleanupKeep") }}
            </Button>
          </div>
          <div
            class="cogx-page-global-backups__cleanup-days flex items-center gap-2 text-xs text-muted-foreground"
          >
            <span class="cogx-page-global-backups__days-label">{{
              t("globalBackups.daysLabel")
            }}</span>
            <Input
              type="number"
              min="1"
              class="h-8 w-20"
              :model-value="olderDays[group.key] ?? '30'"
              @update:model-value="setOlderDays(group.key, String($event))"
            />
            <Button
              bem="cogx-page-global-backups__cleanup-days-button"
              variant="destructive"
              size="sm"
              @click="cleanupByDays(group)"
            >
              {{ t("globalBackups.cleanupDays") }}
            </Button>
          </div>
        </div>
      </SectionCard>
    </div>
    <div class="cogx-page-global-backups__footer flex items-center justify-between gap-2">
      <span class="cogx-page-global-backups__shown text-xs text-muted-foreground">
        {{ t("globalBackups.shown", { count: backups.length, total }) }}
      </span>
      <Button
        v-if="hasMore"
        bem="cogx-page-global-backups__load-more-button"
        variant="outline"
        size="sm"
        :loading="loading"
        @click="load(false)"
      >
        {{ t("globalBackups.loadMore") }}
      </Button>
    </div>
    <ConfirmDialog
      :open="pendingAction !== null"
      :title="
        pendingAction?.kind === 'restore'
          ? t('globalBackups.restore')
          : t('globalBackups.cleanupKeep')
      "
      :description="confirmDescription"
      :confirm-text="
        pendingAction?.kind === 'restore'
          ? t('globalBackups.restore')
          : t('globalBackups.cleanupKeep')
      "
      :cancel-text="t('common.cancel')"
      :destructive="pendingAction?.kind === 'cleanup'"
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingAction = null;
          }
        }
      "
      @confirm="confirmPending"
    />
  </PageShell>
</template>
