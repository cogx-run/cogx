<script setup lang="ts">
// 全局管理 → 安全备份：按工作区与插件分组展示源码快照，支持一键回退与按条数/天数清理。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginBackupView } from "@shared/types/PluginBackupView";
import type { BackupCleanupOptions, HostPushHandler } from "@host-api/host-types";
import { errorMessage } from "@host-api/error";
import { useControlStore } from "@src/control/context";
import { formatBytes, formatTime } from "@src/ui/format";

interface BackupGroup {
  key: string;
  workspaceId: string;
  workspaceName: string;
  pluginId: string;
  pluginRunning: boolean;
  backups: PluginBackupView[];
}

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { activeMenu, domain, workspaces } = store;

const backups = ref<PluginBackupView[]>([]);
const loading = ref(false);
const notice = ref<string | null>(null);
const keepCounts = ref<{ [key: string]: string }>({});
const olderDays = ref<{ [key: string]: string }>({});

// 取工作区展示名；未找到时退回短 ID。
function workspaceName(workspaceId: string): string {
  for (const workspace of workspaces.value) {
    if (workspace.workspace_id === workspaceId) {
      return workspace.name;
    }
  }
  return workspaceId;
}

const groups = computed<BackupGroup[]>(() => {
  const result: BackupGroup[] = [];
  const indexByKey: { [key: string]: number } = {};
  for (const backup of backups.value) {
    const key = `${backup.workspace_id}:${backup.plugin_id}`;
    const existing = indexByKey[key];
    if (existing === undefined) {
      indexByKey[key] = result.length;
      result.push({
        key,
        workspaceId: backup.workspace_id,
        workspaceName: workspaceName(backup.workspace_id),
        pluginId: backup.plugin_id,
        pluginRunning: backup.plugin_running,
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
    backups.value = await api.backup.list();
    notice.value = null;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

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

async function restore(group: BackupGroup, backup: PluginBackupView): Promise<void> {
  if (backup.plugin_running) {
    return;
  }
  const confirmed = window.confirm(
    t("globalBackups.confirmRestore", {
      plugin: group.pluginId,
      version: backup.version,
      time: formatTime(backup.timestamp_ms),
    }),
  );
  if (!confirmed) {
    return;
  }
  try {
    await api.backup.restore(group.workspaceId, group.pluginId, backup.name);
    notice.value = t("globalBackups.restored", {
      plugin: group.pluginId,
      version: backup.version,
    });
    await refresh();
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function cleanup(group: BackupGroup, options: BackupCleanupOptions): Promise<void> {
  try {
    const result = await api.backup.cleanup(group.workspaceId, group.pluginId, options);
    notice.value = t("globalBackups.cleanupNotice", {
      plugin: group.pluginId,
      deleted: result.deleted_backups,
      size: formatBytes(result.freed_bytes),
    });
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function cleanupByKeepCount(group: BackupGroup): void {
  const text = keepCounts.value[group.key] ?? "5";
  const count = parsePositiveInt(text);
  if (count === null) {
    notice.value = t("globalBackups.invalidCount");
    return;
  }
  const confirmed = window.confirm(
    t("globalBackups.confirmCleanupKeep", { plugin: group.pluginId, count }),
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
    t("globalBackups.confirmCleanupDays", { plugin: group.pluginId, days }),
  );
  if (!confirmed) {
    return;
  }
  void cleanup(group, { older_than_days: days });
}

const pushListener: HostPushHandler = (event) => {
  if (event === "plugins-changed") {
    void refresh();
  }
};

watch([domain, activeMenu], () => {
  if (domain.value === "global" && activeMenu.value === "backups") {
    void refresh();
  }
});

onMounted(() => {
  store.pushListeners.add(pushListener);
  if (domain.value === "global" && activeMenu.value === "backups") {
    void refresh();
  }
});

onBeforeUnmount(() => {
  store.pushListeners.delete(pushListener);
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
            <p class="truncate text-xs font-medium text-slate-900">{{ group.pluginId }}</p>
            <p class="truncate text-[10px] text-slate-500">
              {{ group.workspaceName }} · {{ group.workspaceId }}
            </p>
          </div>
          <span
            v-if="group.pluginRunning"
            class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
          >
            {{ t("globalBackups.tagRunning") }}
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
              :disabled="backup.plugin_running"
              :title="backup.plugin_running ? t('globalBackups.restoreDisabledRunning') : undefined"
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
