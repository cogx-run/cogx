<script setup lang="ts">
// 全局管理 → 全局日志：统一筛选表单、表格化结果、分页、导出与清理当前筛选结果。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LogEntryView } from "@cogx/shared/types/LogEntryView";
import type { LogFilter } from "@cogx/shared/types/LogFilter";
import type { LogFilterOptionsResult } from "@cogx/shared/types/LogFilterOptionsResult";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { errorMessage } from "@cogx/ui-api";
import { basename, formatBytes } from "@src/ui/format";
import { phaseText } from "@src/ui/phase";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";
import { Label } from "@src/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const ALL = "__all__";
const PAGE_SIZE = 30;
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const options = ref<LogFilterOptionsResult>({
  log_types: [],
  levels: [],
  workspace_ids: [],
  sources: [],
  partitions: [],
});
const logType = useDraft("logs.logType", ALL);
const level = useDraft("logs.level", ALL);
const workspaceId = useDraft("logs.workspaceId", ALL);
const source = useDraft("logs.source", ALL);
const partition = useDraft("logs.partition", ALL);
const pluginSearch = useDraft("logs.pluginSearch", "");
const fromDate = useDraft("logs.fromDate", "");
const toDate = useDraft("logs.toDate", "");
const entries = ref<LogEntryView[]>([]);
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
const loading = ref(false);
const exporting = ref(false);
const cleaning = ref(false);
const disabling = ref(false);
const exportedOnce = ref(false);
const expandedRaw = ref<{ [key: string]: boolean }>({});
const showFullPath = ref(false);
const notice = useToastNotice();
const pendingConfirm = ref<
  { kind: "cleanup" } | { kind: "disable"; workspaceId: string; pluginId: string } | null
>(null);

const totalPages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)));
const pageNumbers = computed<number[]>(() => {
  const count = totalPages.value;
  const current = page.value;
  const start = Math.max(1, Math.min(current - 2, count - 4));
  const end = Math.min(count, start + 4);
  const pages: number[] = [];
  for (let index = start; index <= end; index += 1) {
    pages.push(index);
  }
  return pages;
});

function levelVariant(value: string): "destructive" | "secondary" {
  const lowered = value.toLowerCase();
  if (lowered === "error" || lowered === "warn" || lowered === "warning") {
    return "destructive";
  }
  return "secondary";
}

function logTypeText(value: string): string {
  if (value === "startup") {
    return t("globalLogs.logTypeStartup");
  }
  if (value === "usage") {
    return t("globalLogs.logTypeUsage");
  }
  return t("globalLogs.logTypeSystem");
}

function partitionText(value: string): string {
  if (value === "window") {
    return t("globalLogs.partitionWindow");
  }
  if (value === "web") {
    return t("globalLogs.partitionWeb");
  }
  if (value === "plugin") {
    return t("globalLogs.partitionPlugin");
  }
  return t("globalLogs.partitionCore");
}

function workspaceLabel(id: string): string {
  for (const item of workspaces.value) {
    if (item.workspace_id === id) {
      return item.name;
    }
  }
  return id;
}

// 组装完整筛选条件：列表、导出与清理共用，空值与非全部选项不传。
function buildFilter(): LogFilter {
  const filter: LogFilter = {};
  if (logType.value !== ALL) {
    filter.log_type = logType.value;
  }
  if (level.value !== ALL) {
    filter.levels = [level.value];
  }
  if (workspaceId.value !== ALL) {
    filter.workspace_id = workspaceId.value;
  }
  if (source.value !== ALL) {
    filter.source = source.value;
  }
  if (partition.value !== ALL) {
    filter.partition = partition.value;
  }
  if (pluginSearch.value.trim().length > 0) {
    filter.plugin_search = pluginSearch.value.trim();
  }
  if (fromDate.value.length > 0) {
    filter.from_date = fromDate.value;
  }
  if (toDate.value.length > 0) {
    filter.to_date = toDate.value;
  }
  return filter;
}

async function loadLogs(targetPage = page.value): Promise<void> {
  if (loading.value) {
    return;
  }
  loading.value = true;
  try {
    const result = await api.log.list({
      filter: buildFilter(),
      page: targetPage,
      page_size: PAGE_SIZE,
    });
    entries.value = result.entries;
    page.value = result.page;
    total.value = result.total;
    hasMore.value = result.has_more;
    expandedRaw.value = {};
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function refreshOptions(): Promise<void> {
  try {
    options.value = await api.log.filters();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function queryFromFirstPage(): void {
  void loadLogs(1);
}

function goToPage(target: number): void {
  if (target < 1 || target > totalPages.value || target === page.value) {
    return;
  }
  void loadLogs(target);
}

async function openLogDir(): Promise<void> {
  try {
    await api.log.open_dir({ target: "root" });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function openExportDir(): Promise<void> {
  try {
    await api.log.open_dir({ target: "exports" });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function exportLogs(): Promise<void> {
  if (exporting.value) {
    return;
  }
  exporting.value = true;
  try {
    const result = await api.log.export({ filter: buildFilter() });
    exportedOnce.value = true;
    const displayPath = showFullPath.value ? result.path : basename(result.path);
    showToast(
      t("globalLogs.exported", {
        count: result.count,
        size: formatBytes(result.bytes),
        path: displayPath,
      }),
      "success",
      {
        label: t("globalLogs.openFolder"),
        onClick: () => {
          void openExportDir();
        },
      },
    );
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    exporting.value = false;
  }
}

function askCleanup(): void {
  pendingConfirm.value = { kind: "cleanup" };
}

// 按当前完整筛选条件逐条清理全部匹配日志（作用全部结果而非当前页）。
async function cleanupLogs(): Promise<void> {
  if (cleaning.value) {
    return;
  }
  cleaning.value = true;
  notice.value = null;
  try {
    const result = await api.log.cleanup({ filter: buildFilter() });
    showToast(
      t("globalLogs.cleaned", {
        entries: result.deleted_entries,
        files: result.deleted_files,
        size: formatBytes(result.freed_bytes),
      }),
      "success",
    );
    await loadLogs(1);
    await refreshOptions();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    cleaning.value = false;
  }
}

function openPermissionWorkspace(targetWorkspaceId: string | null): void {
  if (targetWorkspaceId === null) {
    return;
  }
  store.openWorkspaceDomain(targetWorkspaceId, "plugins");
}

function askDisablePlugin(targetWorkspaceId: string | null, targetPluginId: string | null): void {
  if (targetWorkspaceId === null || targetPluginId === null) {
    return;
  }
  pendingConfirm.value = {
    kind: "disable",
    workspaceId: targetWorkspaceId,
    pluginId: targetPluginId,
  };
}

function rawKey(entry: LogEntryView, index: number): string {
  return `${entry.time}-${index}`;
}

function toggleRaw(key: string, event: Event): void {
  const target = event.target;
  if (!(target instanceof HTMLDetailsElement)) {
    return;
  }
  expandedRaw.value = { ...expandedRaw.value, [key]: target.open };
}

async function disablePlugin(targetWorkspaceId: string, targetPluginId: string): Promise<void> {
  if (disabling.value) {
    return;
  }
  disabling.value = true;
  try {
    await api.plugin.update({
      workspace_id: targetWorkspaceId,
      plugin_id: targetPluginId,
      enabled: false,
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    disabling.value = false;
  }
}

function confirmPending(): void {
  const action = pendingConfirm.value;
  pendingConfirm.value = null;
  if (action === null) {
    return;
  }
  if (action.kind === "cleanup") {
    void cleanupLogs();
    return;
  }
  void disablePlugin(action.workspaceId, action.pluginId);
}

useActivePage({
  domain: "global",
  menu: "logs",
  refresh: async () => {
    await refreshOptions();
    await loadLogs(1);
  },
});

onMounted(() => {
  void refreshOptions();
});
</script>

<template>
  <PageShell
    block="cogx-page-global-logs"
    :title="t('globalLogs.title')"
    :description="t('globalLogs.desc')"
  >
    <SectionCard block="cogx-page-global-logs__filter-card">
      <div
        class="cogx-page-global-logs__filter-grid grid gap-x-4 gap-y-3 sm:grid-cols-2 lg:grid-cols-3"
      >
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.logTypeLabel") }}</Label>
          <Select v-model="logType">
            <SelectTrigger class="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="ALL">{{ t("globalLogs.allTypes") }}</SelectItem>
              <SelectItem v-for="item in options.log_types" :key="item" :value="item">
                {{ logTypeText(item) }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.levelLabel") }}</Label>
          <Select v-model="level">
            <SelectTrigger class="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="ALL">{{ t("globalLogs.allLevels") }}</SelectItem>
              <SelectItem v-for="item in options.levels" :key="item" :value="item">
                {{ item.toUpperCase() }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.workspaceLabel") }}</Label>
          <Select v-model="workspaceId">
            <SelectTrigger class="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="ALL">{{ t("globalLogs.allWorkspaces") }}</SelectItem>
              <SelectItem v-for="item in options.workspace_ids" :key="item" :value="item">
                {{ workspaceLabel(item) }}（{{ item }}）
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.sourceLabel") }}</Label>
          <Select v-model="source">
            <SelectTrigger class="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="ALL">{{ t("globalLogs.allSources") }}</SelectItem>
              <SelectItem v-for="item in options.sources" :key="item" :value="item">
                {{ item }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.partitionLabel") }}</Label>
          <Select v-model="partition">
            <SelectTrigger class="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="ALL">{{ t("globalLogs.allPartitions") }}</SelectItem>
              <SelectItem v-for="item in options.partitions" :key="item" :value="item">
                {{ partitionText(item) }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.pluginLabel") }}</Label>
          <Input v-model="pluginSearch" :placeholder="t('globalLogs.pluginPlaceholder')" />
        </div>
        <div class="cogx-page-global-logs__filter-field flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">{{ t("globalLogs.dateRangeLabel") }}</Label>
          <div class="cogx-page-global-logs__date-range flex items-center gap-1.5">
            <Input v-model="fromDate" type="date" class="flex-1" />
            <span class="cogx-page-global-logs__date-separator text-xs text-muted-foreground">{{
              t("globalLogs.to")
            }}</span>
            <Input v-model="toDate" type="date" class="flex-1" />
          </div>
        </div>
        <div class="cogx-page-global-logs__filter-actions flex items-end gap-2">
          <Button
            bem="cogx-page-global-logs__query-button"
            :loading="loading"
            @click="queryFromFirstPage"
            >{{ t("globalLogs.query") }}</Button
          >
          <Button
            bem="cogx-page-global-logs__open-log-dir-button"
            variant="outline"
            @click="openLogDir"
            >{{ t("globalLogs.openLogDir") }}</Button
          >
          <Button
            v-if="exportedOnce"
            bem="cogx-page-global-logs__open-export-dir-button"
            variant="outline"
            @click="openExportDir"
          >
            {{ t("globalLogs.openExportDir") }}
          </Button>
        </div>
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-global-logs__result-card">
      <div class="cogx-page-global-logs__table-wrap overflow-x-auto">
        <table class="cogx-page-global-logs__table w-full min-w-[760px] border-collapse text-xs">
          <thead class="cogx-page-global-logs__table-head">
            <tr
              class="cogx-page-global-logs__table-head-row border-b border-border text-left text-muted-foreground"
            >
              <th
                class="cogx-page-global-logs__column-header cogx-page-global-logs__column-header--time px-2 py-2 font-medium"
              >
                {{ t("globalLogs.colTime") }}
              </th>
              <th
                class="cogx-page-global-logs__column-header cogx-page-global-logs__column-header--level px-2 py-2 font-medium"
              >
                {{ t("globalLogs.colLevel") }}
              </th>
              <th
                class="cogx-page-global-logs__column-header cogx-page-global-logs__column-header--partition px-2 py-2 font-medium"
              >
                {{ t("globalLogs.colPartition") }}
              </th>
              <th
                class="cogx-page-global-logs__column-header cogx-page-global-logs__column-header--source px-2 py-2 font-medium"
              >
                {{ t("globalLogs.colSource") }}
              </th>
              <th
                class="cogx-page-global-logs__column-header cogx-page-global-logs__column-header--event px-2 py-2 font-medium"
              >
                {{ t("globalLogs.colEvent") }}
              </th>
              <th
                class="cogx-page-global-logs__column-header cogx-page-global-logs__column-header--message px-2 py-2 font-medium"
              >
                {{ t("globalLogs.colMessage") }}
              </th>
            </tr>
          </thead>
          <tbody class="cogx-page-global-logs__table-body">
            <tr v-if="entries.length === 0" class="cogx-page-global-logs__empty-row">
              <td
                colspan="6"
                class="cogx-page-global-logs__empty-cell px-2 py-6 text-center text-muted-foreground"
              >
                {{ loading ? t("globalLogs.loading") : t("globalLogs.empty") }}
              </td>
            </tr>
            <tr
              v-for="(entry, index) in entries"
              :key="rawKey(entry, index)"
              class="cogx-page-global-logs__log-row border-b border-border/40 align-top"
            >
              <td
                class="cogx-page-global-logs__cell cogx-page-global-logs__cell--time whitespace-nowrap px-2 py-2 text-muted-foreground"
              >
                {{ entry.time }}
              </td>
              <td class="cogx-page-global-logs__cell cogx-page-global-logs__cell--level px-2 py-2">
                <Badge :variant="levelVariant(entry.level)">{{ entry.level.toUpperCase() }}</Badge>
              </td>
              <td
                class="cogx-page-global-logs__cell cogx-page-global-logs__cell--partition whitespace-nowrap px-2 py-2 text-muted-foreground"
              >
                {{ partitionText(entry.partition) }}
              </td>
              <td
                class="cogx-page-global-logs__cell cogx-page-global-logs__cell--source px-2 py-2 text-muted-foreground"
              >
                <span
                  v-if="entry.workspace_id || entry.plugin_id"
                  class="cogx-page-global-logs__source cogx-selectable"
                >
                  {{
                    [entry.workspace_id ?? "", entry.plugin_id ?? ""].filter(Boolean).join(" · ")
                  }}
                </span>
              </td>
              <td class="cogx-page-global-logs__cell cogx-page-global-logs__cell--event px-2 py-2">
                <div class="cogx-page-global-logs__event flex flex-col gap-1">
                  <span class="cogx-page-global-logs__event-name font-medium text-foreground">
                    {{
                      entry.log_type === "startup" && entry.event
                        ? phaseText(entry.event, t)
                        : entry.event
                    }}
                  </span>
                  <span
                    v-if="entry.result"
                    class="cogx-page-global-logs__event-result text-muted-foreground"
                    >{{ entry.result }}</span
                  >
                  <div
                    class="cogx-page-global-logs__event-actions flex flex-wrap items-center gap-1.5"
                  >
                    <Button
                      v-if="entry.result === 'PERMISSION_DENIED' && entry.workspace_id"
                      bem="cogx-page-global-logs__goto-permissions-button"
                      variant="outline"
                      size="xs"
                      @click="openPermissionWorkspace(entry.workspace_id)"
                    >
                      {{ t("globalLogs.gotoPermissions") }}
                    </Button>
                    <Button
                      v-if="
                        entry.event === 'plugin.rate_limit' && entry.workspace_id && entry.plugin_id
                      "
                      bem="cogx-page-global-logs__disable-plugin-button"
                      variant="destructive"
                      size="xs"
                      @click="askDisablePlugin(entry.workspace_id, entry.plugin_id)"
                    >
                      {{ t("globalLogs.disablePlugin") }}
                    </Button>
                  </div>
                </div>
              </td>
              <td
                class="cogx-page-global-logs__cell cogx-page-global-logs__cell--message px-2 py-2"
              >
                <p
                  v-if="entry.message"
                  class="cogx-page-global-logs__message cogx-selectable break-all text-muted-foreground"
                >
                  {{ entry.message }}
                </p>
                <details
                  class="cogx-page-global-logs__raw text-muted-foreground"
                  @toggle="toggleRaw(rawKey(entry, index), $event)"
                >
                  <summary class="cogx-page-global-logs__raw-summary cursor-pointer select-none">
                    {{ t("globalLogs.details") }}
                  </summary>
                  <pre
                    v-if="expandedRaw[rawKey(entry, index)] === true"
                    class="cogx-page-global-logs__raw-content cogx-selectable mt-1 max-h-64 overflow-auto rounded-md bg-muted p-2 text-xs text-foreground"
                    >{{ JSON.stringify(entry.raw, null, 2) }}</pre>
                </details>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div class="cogx-page-global-logs__pagination flex items-center justify-end gap-1">
        <Button
          bem="cogx-page-global-logs__prev-page-button"
          variant="outline"
          size="sm"
          :disabled="loading || page <= 1"
          @click="goToPage(page - 1)"
        >
          {{ t("globalLogs.prevPage") }}
        </Button>
        <Button
          v-for="number in pageNumbers"
          :key="number"
          bem="cogx-page-global-logs__page-button"
          :variant="number === page ? 'default' : 'outline'"
          size="sm"
          :disabled="loading"
          @click="goToPage(number)"
        >
          {{ number }}
        </Button>
        <Button
          bem="cogx-page-global-logs__next-page-button"
          variant="outline"
          size="sm"
          :disabled="loading || !hasMore"
          @click="goToPage(page + 1)"
        >
          {{ t("globalLogs.nextPage") }}
        </Button>
        <span class="cogx-page-global-logs__page-summary ml-2 text-xs text-muted-foreground">
          {{ t("globalLogs.pageSummary", { page, pages: totalPages, total }) }}
        </span>
      </div>
      <div
        class="cogx-page-global-logs__actions flex flex-wrap items-center gap-2 border-t border-border/50 pt-3"
      >
        <Button
          bem="cogx-page-global-logs__export-button"
          variant="outline"
          :loading="exporting"
          @click="exportLogs"
        >
          {{ t("globalLogs.export") }}
        </Button>
        <Button
          bem="cogx-page-global-logs__cleanup-button"
          variant="destructive"
          :loading="cleaning"
          @click="askCleanup"
        >
          {{ t("globalLogs.cleanupFiltered") }}
        </Button>
        <div class="cogx-page-global-logs__fullpath flex items-center gap-1.5">
          <Checkbox id="cogx-log-fullpath" v-model="showFullPath" />
          <Label
            for="cogx-log-fullpath"
            class="cursor-pointer text-xs font-normal text-muted-foreground"
          >
            {{ t("globalLogs.showFullPath") }}
          </Label>
        </div>
      </div>
    </SectionCard>
    <ConfirmDialog
      :open="pendingConfirm !== null"
      :title="
        pendingConfirm?.kind === 'disable' ? t('globalLogs.disablePlugin') : t('globalLogs.cleanup')
      "
      :description="
        pendingConfirm?.kind === 'disable'
          ? t('globalLogs.confirmDisable', { plugin: pendingConfirm.pluginId })
          : pendingConfirm?.kind === 'cleanup'
            ? t('globalLogs.confirmCleanup')
            : ''
      "
      :confirm-text="
        pendingConfirm?.kind === 'disable' ? t('globalLogs.disablePlugin') : t('globalLogs.cleanup')
      "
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
