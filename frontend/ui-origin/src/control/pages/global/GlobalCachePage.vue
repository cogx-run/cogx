<script setup lang="ts">
// 全局管理 → 缓存管理：导入会话状态、二次导入、按会话清理与清空缓存。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { ImportHistoryView } from "@cogx/shared/types/ImportHistoryView";
import type { ImportSessionView } from "@cogx/shared/types/ImportSessionView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { formatBytes, formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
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

// SelectItem 不接受空字符串 value；没有已打开工作区时用哨兵值占位，实际目标仍为空字符串。
const NO_WORKSPACE_VALUE = "__none__";
const PAGE_SIZE = 30;
const report = ref<CacheListView | null>(null);
const loading = ref(false);
const reimportingId = ref<string | null>(null);
const cleaning = ref(false);
const notice = useToastNotice();
const targetWorkspaceId = useDraft("cache.targetWorkspaceId", "");
const page = ref(1);
const pendingClean = ref<{ kind: "session"; session: ImportSessionView } | { kind: "all" } | null>(
  null,
);

const openWorkspaces = computed(() => workspaces.value.filter((item) => item.open));
const totalBytes = computed(() => report.value?.total_bytes ?? 0);

// 把会话状态码映射为当前语言的状态文案。
function sessionStatusText(status: string): string {
  switch (status) {
    case "uploading":
      return t("globalCache.statusUploading");
    case "uploaded":
      return t("globalCache.statusUploaded");
    case "extracting":
      return t("globalCache.statusExtracting");
    case "extracted":
      return t("globalCache.statusExtracted");
    case "interrupted":
      return t("globalCache.statusInterrupted");
    case "failed":
      return t("globalCache.statusFailed");
    case "imported":
      return t("globalCache.statusImported");
    case "import_failed":
      return t("globalCache.statusImportFailed");
    case "corrupted":
      return t("globalCache.statusCorrupted");
    default:
      return status;
  }
}

function canReimport(session: ImportSessionView): boolean {
  return (
    session.status === "imported" ||
    session.status === "extracted" ||
    session.status === "import_failed" ||
    session.status === "uploaded"
  );
}

// 把一条导入历史里的插件与主题最终名合并成展示列表。
function historyNames(history: ImportHistoryView): string[] {
  const names: string[] = [];
  for (const plugin of history.plugins) {
    names.push(plugin.plugin_name);
  }
  for (const theme of history.themes) {
    names.push(theme.theme_name);
  }
  return names;
}

// 加载缓存会话：reset 为 true 时重载第一页，否则追加下一页；排序、分页与总占用统计均在 Rust 端完成。
async function loadCache(reset = true): Promise<void> {
  if (loading.value && !reset) {
    return;
  }
  loading.value = true;
  try {
    const targetPage = reset ? 1 : page.value + 1;
    const loaded = await api.cache.list({ page: targetPage, page_size: PAGE_SIZE });
    if (reset || report.value === null) {
      report.value = loaded;
    } else {
      report.value = {
        ...loaded,
        sessions: [...report.value.sessions, ...loaded.sessions],
      };
    }
    page.value = loaded.page;
    notice.value = null;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function refresh(): Promise<void> {
  await loadCache(true);
}

async function reimport(session: ImportSessionView): Promise<void> {
  if (reimportingId.value !== null) {
    return;
  }
  if (targetWorkspaceId.value.length === 0) {
    notice.value = t("globalCache.pickWorkspace");
    return;
  }
  reimportingId.value = session.staging_id;
  try {
    await api.plugin.import.prepare({ staging_id: session.staging_id });
    const result = await api.plugin.import.commit({
      workspace_id: targetWorkspaceId.value,
      staging_ids: [session.staging_id],
    });
    const outcome = result.outcomes[0];
    if (outcome === undefined || !outcome.ok) {
      notice.value = outcome?.error_message ?? t("globalCache.importFailed");
      return;
    }
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    reimportingId.value = null;
  }
}

function askCleanSession(session: ImportSessionView): void {
  pendingClean.value = { kind: "session", session };
}

async function askClearAll(): Promise<void> {
  if (report.value === null) {
    await loadCache();
  }
  pendingClean.value = { kind: "all" };
}

const confirmDescription = computed(() => {
  const pending = pendingClean.value;
  if (pending === null) {
    return "";
  }
  if (pending.kind === "all") {
    return t("globalCache.confirmClearAll", { size: formatBytes(totalBytes.value) });
  }
  return t("globalCache.confirmCleanSession", {
    name: pending.session.source_name,
    size: formatBytes(pending.session.dir_bytes),
  });
});

async function confirmClean(): Promise<void> {
  const pending = pendingClean.value;
  pendingClean.value = null;
  if (pending === null || cleaning.value) {
    return;
  }
  cleaning.value = true;
  try {
    if (pending.kind === "all") {
      await api.cache.clean({ clear_all: true });
    } else {
      await api.cache.clean({
        staging_ids: [pending.session.staging_id],
        clear_all: false,
      });
    }
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    cleaning.value = false;
  }
}

watch(openWorkspaces, (list) => {
  if (!list.some((item) => item.workspace_id === targetWorkspaceId.value)) {
    targetWorkspaceId.value = list[0]?.workspace_id ?? "";
  }
});

onMounted(() => {
  targetWorkspaceId.value = openWorkspaces.value[0]?.workspace_id ?? "";
});

useActivePage({ domain: "global", menu: "cache", refresh });
</script>

<template>
  <PageShell
    block="cogx-page-global-cache"
    :title="t('globalCache.title')"
    :description="t('globalCache.desc')"
  >
    <SectionCard block="cogx-page-global-cache__summary-card">
      <div
        class="cogx-page-global-cache__summary flex flex-wrap items-center justify-between gap-3"
      >
        <div class="cogx-page-global-cache__summary-info flex min-w-0 flex-col gap-0.5">
          <span
            v-if="report !== null"
            class="cogx-page-global-cache__total text-sm font-medium text-foreground"
          >
            {{
              t("globalCache.total", {
                size: formatBytes(totalBytes),
                sessions: report.total,
              })
            }}
          </span>
          <span v-else class="cogx-page-global-cache__unread text-sm text-muted-foreground">{{
            t("globalCache.unread")
          }}</span>
          <span
            v-if="report !== null"
            class="cogx-page-global-cache__root cogx-selectable break-all text-xs text-muted-foreground"
          >
            {{ report.cache_root }}
          </span>
        </div>
        <div class="cogx-page-global-cache__toolbar flex flex-wrap items-center gap-2">
          <Select
            :model-value="targetWorkspaceId.length > 0 ? targetWorkspaceId : NO_WORKSPACE_VALUE"
            @update:model-value="
              (value) => {
                const next = String(value);
                targetWorkspaceId = next === NO_WORKSPACE_VALUE ? '' : next;
              }
            "
          >
            <SelectTrigger class="w-64">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-if="openWorkspaces.length === 0" :value="NO_WORKSPACE_VALUE">
                {{ t("globalCache.noOpenWorkspace") }}
              </SelectItem>
              <SelectItem
                v-for="item in openWorkspaces"
                :key="item.workspace_id"
                :value="item.workspace_id"
              >
                {{ t("globalCache.importTo", { name: item.name, id: item.workspace_id }) }}
              </SelectItem>
            </SelectContent>
          </Select>
          <Button
            bem="cogx-page-global-cache__refresh-button"
            variant="outline"
            :loading="loading"
            @click="refresh"
          >
            {{ t("globalCache.refresh") }}
          </Button>
          <Button
            bem="cogx-page-global-cache__clear-all-button"
            variant="destructive"
            @click="askClearAll"
          >
            {{ t("globalCache.clearAll") }}
          </Button>
        </div>
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-global-cache__session-card">
      <div v-if="report !== null && report.total === 0" class="cogx-page-global-cache__empty">
        <EmptyState :title="t('globalCache.empty')" />
      </div>
      <div v-else class="cogx-page-global-cache__session-list flex flex-col gap-2">
        <Card
          v-for="session in report?.sessions ?? []"
          :key="session.staging_id"
          bem="cogx-page-global-cache__session"
          class="gap-0 bg-muted/30 py-4"
        >
          <CardContent class="flex flex-col gap-2 px-4">
            <div
              class="cogx-page-global-cache__session-header flex flex-wrap items-start justify-between gap-2"
            >
              <div class="cogx-page-global-cache__session-info flex min-w-0 flex-col gap-0.5">
                <span
                  class="cogx-page-global-cache__session-name truncate text-sm font-medium text-foreground"
                >
                  {{ session.source_name }}
                </span>
                <span class="cogx-page-global-cache__session-meta text-xs text-muted-foreground">
                  {{ session.kind }} · {{ session.staging_id }} ·
                  {{ formatBytes(session.dir_bytes) }} ·
                  {{ t("globalCache.updated", { time: formatTime(session.updated_at) }) }}
                </span>
              </div>
              <Badge variant="secondary">{{ sessionStatusText(session.status) }}</Badge>
            </div>
            <p
              v-if="session.error"
              class="cogx-page-global-cache__session-error cogx-selectable break-all text-xs text-destructive"
            >
              {{ session.error }}
            </p>
            <div
              v-if="session.imports.length > 0"
              class="cogx-page-global-cache__history flex flex-col gap-0.5 text-xs text-muted-foreground"
            >
              <span class="cogx-page-global-cache__history-label">{{
                t("globalCache.history")
              }}</span>
              <span
                v-for="(history, index) in session.imports"
                :key="index"
                class="cogx-page-global-cache__history-item"
              >
                {{ history.workspace_id }} · {{ formatTime(history.imported_at) }} ·
                {{ historyNames(history).join(t("common.listSeparator")) }}
              </span>
            </div>
            <div class="cogx-page-global-cache__session-actions flex flex-wrap items-center gap-2">
              <Button
                v-if="canReimport(session)"
                bem="cogx-page-global-cache__reimport-button"
                variant="outline"
                size="sm"
                :loading="reimportingId === session.staging_id"
                @click="reimport(session)"
              >
                {{
                  session.status === "imported"
                    ? t("globalCache.reimport")
                    : t("globalCache.import")
                }}
              </Button>
              <Button
                bem="cogx-page-global-cache__clean-session-button"
                variant="destructive"
                size="sm"
                @click="askCleanSession(session)"
              >
                {{ t("globalCache.cleanSession") }}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
      <div
        v-if="report !== null && report.total > 0"
        class="cogx-page-global-cache__footer flex items-center justify-between gap-2"
      >
        <span class="cogx-page-global-cache__shown text-xs text-muted-foreground">
          {{ t("globalCache.shown", { count: report.sessions.length, total: report.total }) }}
        </span>
        <Button
          v-if="report.has_more"
          bem="cogx-page-global-cache__load-more-button"
          variant="outline"
          size="sm"
          :loading="loading"
          @click="loadCache(false)"
        >
          {{ t("globalCache.loadMore") }}
        </Button>
      </div>
    </SectionCard>
    <ConfirmDialog
      :open="pendingClean !== null"
      :title="
        pendingClean?.kind === 'all' ? t('globalCache.clearAll') : t('globalCache.cleanSession')
      "
      :description="confirmDescription"
      :confirm-text="
        pendingClean?.kind === 'all' ? t('globalCache.clearAll') : t('globalCache.cleanSession')
      "
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingClean = null;
          }
        }
      "
      @confirm="confirmClean"
    />
  </PageShell>
</template>
