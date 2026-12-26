<script setup lang="ts">
// 全局管理 → 全局日志：筛选、分页加载、导出与按日期清理。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LogEntryView } from "@cogx/shared/types/LogEntryView";
import type { LogListParams } from "@cogx/shared/types/LogListParams";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";
import { basename, formatBytes } from "@src/ui/format";
import { phaseText } from "@src/ui/phase";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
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

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

// SelectItem 不接受空字符串 value；“全部”筛选项用哨兵值，查询前映射为不传该字段。
const ALL_FILTER_VALUE = "__all__";
const logType = ref(ALL_FILTER_VALUE);
const levels = ref<string[]>([]);
const workspaceId = ref(ALL_FILTER_VALUE);
const pluginId = ref("");
const entries = ref<LogEntryView[]>([]);
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
const loading = ref(false);
const showFullPath = ref(false);
const fromDate = ref("");
const toDate = ref("");
const notice = ref<string | null>(null);
const exportInfo = ref<string | null>(null);
const cleanupInfo = ref<string | null>(null);
const listEl = ref<HTMLElement | null>(null);
const pendingConfirm = ref<
  { kind: "cleanup" } | { kind: "disable"; workspaceId: string; pluginId: string } | null
>(null);

function levelVariant(level: string): "destructive" | "secondary" {
  const lowered = level.toLowerCase();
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

function currentFilter(): LogListParams {
  const filter: LogListParams = {};
  if (logType.value !== ALL_FILTER_VALUE) {
    filter.log_type = logType.value;
  }
  if (levels.value.length > 0) {
    filter.levels = [...levels.value];
  }
  if (workspaceId.value !== ALL_FILTER_VALUE) {
    filter.workspace_id = workspaceId.value;
  }
  if (pluginId.value.trim().length > 0) {
    filter.plugin_id = pluginId.value.trim();
  }
  return filter;
}

async function loadLogs(reset: boolean): Promise<void> {
  if (loading.value) {
    return;
  }
  loading.value = true;
  if (reset) {
    notice.value = null;
    exportInfo.value = null;
    cleanupInfo.value = null;
  }
  try {
    const nextPage = reset ? 1 : page.value + 1;
    const result = await api.log.list({
      ...currentFilter(),
      page: nextPage,
      page_size: 200,
    });
    entries.value = reset ? result.entries : entries.value.concat(result.entries);
    page.value = result.page;
    total.value = result.total;
    hasMore.value = result.has_more;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function exportLogs(): Promise<void> {
  try {
    const result = await api.log.export(currentFilter());
    const displayPath = showFullPath.value ? result.path : basename(result.path);
    exportInfo.value = t("globalLogs.exported", {
      count: result.count,
      size: formatBytes(result.bytes),
      path: displayPath,
    });
    notice.value = null;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function askCleanup(): void {
  if (fromDate.value.length === 0 && toDate.value.length === 0) {
    notice.value = t("globalLogs.pickDates");
    return;
  }
  pendingConfirm.value = { kind: "cleanup" };
}

async function cleanupLogs(): Promise<void> {
  try {
    const params: { log_type?: string; from_date?: string; to_date?: string } = {};
    if (logType.value !== ALL_FILTER_VALUE) {
      params.log_type = logType.value;
    }
    if (fromDate.value.length > 0) {
      params.from_date = fromDate.value;
    }
    if (toDate.value.length > 0) {
      params.to_date = toDate.value;
    }
    const result = await api.log.cleanup(params);
    cleanupInfo.value = t("globalLogs.cleaned", {
      files: result.deleted_files,
      size: formatBytes(result.freed_bytes),
    });
    await loadLogs(true);
  } catch (error) {
    notice.value = errorMessage(error);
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

async function disablePlugin(targetWorkspaceId: string, targetPluginId: string): Promise<void> {
  try {
    await api.plugin.set({
      workspace_id: targetWorkspaceId,
      plugin_id: targetPluginId,
      enabled: false,
    });
    notice.value = t("globalLogs.disabledNotice", { plugin: targetPluginId });
  } catch (error) {
    notice.value = errorMessage(error);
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

function toggleLevel(value: string, checked: boolean): void {
  const next = levels.value.filter((item) => item !== value);
  if (checked) {
    next.push(value);
  }
  levels.value = next;
}

useActivePage({
  domain: "global",
  menu: "logs",
  refresh: () => loadLogs(true),
});
</script>

<template>
  <PageShell :title="t('globalLogs.title')" :description="t('globalLogs.desc')">
    <p v-if="notice !== null" class="text-sm text-destructive">{{ notice }}</p>
    <p v-if="exportInfo !== null" class="text-sm text-muted-foreground">{{ exportInfo }}</p>
    <p v-if="cleanupInfo !== null" class="text-sm text-muted-foreground">{{ cleanupInfo }}</p>
    <SectionCard>
      <div class="flex flex-wrap items-center gap-3">
        <Select v-model="logType">
          <SelectTrigger class="w-40">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem :value="ALL_FILTER_VALUE">{{ t("globalLogs.allTypes") }}</SelectItem>
            <SelectItem value="system">{{ t("globalLogs.typeSystem") }}</SelectItem>
            <SelectItem value="startup">{{ t("globalLogs.typeStartup") }}</SelectItem>
            <SelectItem value="usage">{{ t("globalLogs.typeUsage") }}</SelectItem>
          </SelectContent>
        </Select>
        <div class="flex items-center gap-3">
          <div class="flex items-center gap-1.5">
            <Checkbox
              id="cogx-log-info"
              :model-value="levels.includes('info')"
              @update:model-value="toggleLevel('info', $event === true)"
            />
            <Label for="cogx-log-info" class="cursor-pointer text-sm font-normal">Info</Label>
          </div>
          <div class="flex items-center gap-1.5">
            <Checkbox
              id="cogx-log-warn"
              :model-value="levels.includes('warn')"
              @update:model-value="toggleLevel('warn', $event === true)"
            />
            <Label for="cogx-log-warn" class="cursor-pointer text-sm font-normal">Warn</Label>
          </div>
          <div class="flex items-center gap-1.5">
            <Checkbox
              id="cogx-log-error"
              :model-value="levels.includes('error')"
              @update:model-value="toggleLevel('error', $event === true)"
            />
            <Label for="cogx-log-error" class="cursor-pointer text-sm font-normal">Error</Label>
          </div>
        </div>
        <Select v-model="workspaceId">
          <SelectTrigger class="w-56">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem :value="ALL_FILTER_VALUE">{{ t("globalLogs.allWorkspaces") }}</SelectItem>
            <SelectItem
              v-for="item in workspaces"
              :key="item.workspace_id"
              :value="item.workspace_id"
            >
              {{ t("switcher.workspaceItem", { name: item.name, id: item.workspace_id }) }}
            </SelectItem>
          </SelectContent>
        </Select>
        <Input v-model="pluginId" class="w-52" :placeholder="t('globalLogs.pluginPlaceholder')" />
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button @click="loadLogs(true)">{{ t("globalLogs.query") }}</Button>
        <Button variant="outline" @click="exportLogs">{{ t("globalLogs.export") }}</Button>
        <div class="flex items-center gap-1.5">
          <Checkbox id="cogx-log-fullpath" v-model="showFullPath" />
          <Label
            for="cogx-log-fullpath"
            class="cursor-pointer text-xs font-normal text-muted-foreground"
          >
            {{ t("globalLogs.showFullPath") }}
          </Label>
        </div>
        <Input v-model="fromDate" type="date" class="w-40" />
        <span class="text-xs text-muted-foreground">{{ t("globalLogs.to") }}</span>
        <Input v-model="toDate" type="date" class="w-40" />
        <Button variant="destructive" @click="askCleanup">{{ t("globalLogs.cleanup") }}</Button>
      </div>
    </SectionCard>
    <SectionCard>
      <div ref="listEl" class="flex max-h-[520px] flex-col gap-2 overflow-y-auto pr-1">
        <EmptyState
          v-if="entries.length === 0"
          :title="loading ? t('globalLogs.loading') : t('globalLogs.empty')"
        />
        <Card
          v-for="(entry, index) in entries"
          :key="`${entry.time}-${index}`"
          class="cogx-selectable gap-0 bg-muted/30 py-3"
        >
          <CardContent class="flex flex-col gap-1 px-3">
            <div class="flex flex-wrap items-center gap-2 text-xs">
              <span class="text-muted-foreground">{{ entry.time }}</span>
              <Badge :variant="levelVariant(entry.level)">{{ entry.level.toUpperCase() }}</Badge>
              <Badge variant="outline">{{ logTypeText(entry.log_type) }}</Badge>
              <span v-if="entry.event" class="font-medium text-foreground">
                {{ entry.log_type === "startup" ? phaseText(entry.event, t) : entry.event }}
              </span>
              <span v-if="entry.result" class="text-muted-foreground">{{ entry.result }}</span>
              <span v-if="entry.elapsed_ms !== null" class="text-muted-foreground">
                {{ entry.elapsed_ms }} ms
              </span>
              <span v-if="entry.workspace_id || entry.plugin_id" class="text-muted-foreground">
                {{ [entry.workspace_id ?? "", entry.plugin_id ?? ""].filter(Boolean).join(" · ") }}
              </span>
              <Button
                v-if="entry.result === 'PERMISSION_DENIED' && entry.workspace_id"
                variant="outline"
                size="xs"
                class="ml-auto"
                @click="openPermissionWorkspace(entry.workspace_id)"
              >
                {{ t("globalLogs.gotoPermissions") }}
              </Button>
              <Button
                v-if="entry.event === 'plugin.rate_limit' && entry.workspace_id && entry.plugin_id"
                variant="destructive"
                size="xs"
                class="ml-auto"
                @click="askDisablePlugin(entry.workspace_id, entry.plugin_id)"
              >
                {{ t("globalLogs.disablePlugin") }}
              </Button>
            </div>
            <p v-if="entry.message" class="break-all text-xs text-muted-foreground">
              {{ entry.message }}
            </p>
            <details class="text-xs text-muted-foreground">
              <summary class="cursor-pointer select-none">{{ t("globalLogs.details") }}</summary>
              <pre class="mt-1 overflow-x-auto rounded-md bg-muted p-2 text-xs text-foreground">{{
                JSON.stringify(entry.raw, null, 2)
              }}</pre>
            </details>
          </CardContent>
        </Card>
      </div>
      <div class="flex items-center justify-between gap-2">
        <span class="text-xs text-muted-foreground">
          {{
            t("globalLogs.shown", {
              count: entries.length,
              more: hasMore ? t("globalLogs.moreSuffix") : "",
            })
          }}
        </span>
        <Button
          v-if="hasMore"
          variant="outline"
          size="sm"
          :disabled="loading"
          @click="loadLogs(false)"
        >
          {{ t("globalLogs.loadMore") }}
        </Button>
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
