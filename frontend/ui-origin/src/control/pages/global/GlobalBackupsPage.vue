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

interface BackupGroup {
  key: string;
  kind: BackupKind;
  workspaceId: string | null;
  workspaceName: string;
  targetId: string;
  inUse: boolean;
  backups: BackupView[];
}

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const backups = ref<BackupView[]>([]);
const loading = ref(false);
const keepCounts = ref<{ [key: string]: string }>({});
const olderDays = ref<{ [key: string]: string }>({});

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

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    const result = await api.backup.list();
    backups.value = [...result.backups].sort((left, right) => {
      if (left.kind !== right.kind) {
        return left.kind.localeCompare(right.kind);
      }
      const leftWorkspace = left.workspace_id ?? "";
      const rightWorkspace = right.workspace_id ?? "";
      if (leftWorkspace !== rightWorkspace) {
        return leftWorkspace.localeCompare(rightWorkspace);
      }
      if (left.target_id !== right.target_id) {
        return left.target_id.localeCompare(right.target_id);
      }
      if (left.timestamp_ms !== right.timestamp_ms) {
        return right.timestamp_ms - left.timestamp_ms;
      }
      return right.name.localeCompare(left.name);
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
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

async function restore(group: BackupGroup, backup: BackupView): Promise<void> {
  if (backup.in_use) {
    return;
  }
  const confirmed = window.confirm(
    t("globalBackups.confirmRestore", {
      target: group.targetId,
      version: backup.version,
      time: formatTime(backup.timestamp_ms),
    }),
  );
  if (!confirmed) {
    return;
  }
  await run(async () => {
    await api.backup.restore({ ...targetOf(group), name: backup.name });
    notice.value = t("globalBackups.restored", {
      target: group.targetId,
      version: backup.version,
    });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  });
}

async function cleanup(
  group: BackupGroup,
  options: Pick<BackupCleanupParams, "keep_count" | "older_than_days">,
): Promise<void> {
  await run(async () => {
    const result = await api.backup.cleanup({ ...targetOf(group), ...options });
    notice.value = t("globalBackups.cleanupNotice", {
      target: group.targetId,
      deleted: result.deleted_backups,
      size: formatBytes(result.freed_bytes),
    });
  });
}

function cleanupByKeepCount(group: BackupGroup): void {
  const text = keepCounts.value[group.key] ?? "5";
  const count = parsePositiveInt(text);
  if (count === null) {
    notice.value = t("globalBackups.invalidCount");
    return;
  }
  const confirmed = window.confirm(
    t("globalBackups.confirmCleanupKeep", { target: group.targetId, count }),
  );
  if (!confirmed) {
    return;
  }
  void cleanup(group, { keep_count: count });
}

function cleanupByDays(group: BackupGroup): void {
  const text = olderDays.value[group.key] ?? "30";
  const days = parsePositiveInt(text);
  if (days === null) {
    notice.value = t("globalBackups.invalidCount");
    return;
  }
  const confirmed = window.confirm(
    t("globalBackups.confirmCleanupDays", { target: group.targetId, days }),
  );
  if (!confirmed) {
    return;
  }
  void cleanup(group, { older_than_days: days });
}

useActivePage({
  domain: "global",
  menu: "backups",
  refresh,
  pushEvents: ["plugins-changed", "theme-changed"],
});
</script>

<template>
  <section class="flex flex-col gap-4 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("globalBackups.title") }}</h2>
        <p class="text-xs text-slate-500">{{ t("globalBackups.desc") }}</p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:opacity-50"
        :disabled="loading"
        @click="refresh"
      >
        {{ loading ? t("globalBackups.loading") : t("globalBackups.refresh") }}
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>

    <p v-if="!loading && groups.length === 0" class="text-xs text-slate-400">
      {{ t("globalBackups.empty") }}
    </p>

    <div class="flex flex-col gap-3">
      <div
        v-for="group in groups"
        :key="group.key"
        class="flex flex-col gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="min-w-0">
            <p class="truncate text-xs font-medium text-slate-900">{{ group.targetId }}</p>
            <p class="truncate text-[10px] text-slate-500">
              {{ kindLabel(group.kind) }} · {{ group.workspaceName }}
            </p>
          </div>
          <span
            v-if="group.inUse"
            class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
          >
            {{ t("globalBackups.tagInUse") }}
          </span>
        </div>

        <div class="flex flex-col gap-1.5">
          <div
            v-for="backup in group.backups"
            :key="backup.name"
            class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-white px-2 py-1.5"
          >
            <div class="flex min-w-0 flex-col gap-0.5">
              <span class="text-xs text-slate-800">
                v{{ backup.version }} · {{ formatTime(backup.timestamp_ms) }}
              </span>
              <span class="truncate text-[10px] text-slate-500">
                {{ backup.name }} · {{ formatBytes(backup.size_bytes) }}
              </span>
            </div>
            <button
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:cursor-not-allowed disabled:opacity-50"
              :disabled="backup.in_use"
              :title="backup.in_use ? t('globalBackups.restoreDisabledInUse') : undefined"
              @click="restore(group, backup)"
            >
              {{ t("globalBackups.restore") }}
            </button>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2 border-t border-slate-200 pt-2">
          <label class="flex items-center gap-1 text-[11px] text-slate-600">
            <span>{{ t("globalBackups.keepLabel") }}</span>
            <input
              type="number"
              min="1"
              class="w-16 rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px]"
              :value="keepCounts[group.key] ?? '5'"
              @input="setKeepCount(group.key, ($event.target as HTMLInputElement).value)"
            />
            <button
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="cleanupByKeepCount(group)"
            >
              {{ t("globalBackups.cleanupKeep") }}
            </button>
          </label>
          <label class="flex items-center gap-1 text-[11px] text-slate-600">
            <span>{{ t("globalBackups.daysLabel") }}</span>
            <input
              type="number"
              min="1"
              class="w-16 rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px]"
              :value="olderDays[group.key] ?? '30'"
              @input="setOlderDays(group.key, ($event.target as HTMLInputElement).value)"
            />
            <button
              type="button"
              class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
              @click="cleanupByDays(group)"
            >
              {{ t("globalBackups.cleanupDays") }}
            </button>
          </label>
        </div>
      </div>
    </div>
  </section>
</template>
