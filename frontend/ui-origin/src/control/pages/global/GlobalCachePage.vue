<script setup lang="ts">
// 全局管理 → 缓存管理：表格展示导入缓存，支持状态/关键字筛选、再次导入（内嵌弹窗选工作区）与删除。

import { setNotice } from "@src/control/toast";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { ImportSessionView } from "@cogx/shared/types/ImportSessionView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { formatBytes, formatTime } from "@src/ui/format";
import { DEFAULT_PAGE_SIZE } from "@src/ui/pagination";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const PAGE_SIZE = DEFAULT_PAGE_SIZE;
const STATUS_OPTIONS = [
  "all",
  "uploading",
  "uploaded",
  "extracting",
  "extracted",
  "interrupted",
  "failed",
  "imported",
  "import_failed",
  "corrupted",
];

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const report = ref<CacheListView | null>(null);
const loading = ref(false);
const reimportingId = ref<string | null>(null);
const deletingId = ref<string | null>(null);
const statusFilter = ref("all");
const searchText = useDraft("cache.searchText", "");
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
const reimportTarget = ref<ImportSessionView | null>(null);
const reimportWorkspaceId = ref("");
const cleaningLaunchers = ref(false);
let searchTimer: ReturnType<typeof setTimeout> | null = null;

const totalBytes = computed(() => report.value?.total_bytes ?? 0);
const totalPages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)));
const launcherCache = computed(
  () => report.value?.launcher_cache ?? { count: 0, size_bytes: 0, updated_at: 0 },
);
const launcherCacheUpdatedText = computed(() =>
  launcherCache.value.updated_at > 0
    ? t("globalCache.launcherCacheUpdated", { time: formatTime(launcherCache.value.updated_at) })
    : t("globalCache.launcherCacheNever"),
);

// 清理程序启动器扫描缓存（含图标），清理后下次进入程序启动器页会重新扫描。
async function cleanLauncherCache(): Promise<void> {
  if (cleaningLaunchers.value) {
    return;
  }
  cleaningLaunchers.value = true;
  try {
    const result = await api.cache.clean({ clear_launchers: true });
    setNotice(
      t("globalCache.launcherCacheCleaned", {
        size: formatBytes(result.freed_bytes),
      }),
    );
    await loadCache(page.value);
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    cleaningLaunchers.value = false;
  }
}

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

// 可再次导入：缓存处于可导入状态，且导入记录包含插件（纯主题记录不提供再次导入）。
function canReimport(session: ImportSessionView): boolean {
  const statusReady =
    session.status === "imported" ||
    session.status === "extracted" ||
    session.status === "import_failed" ||
    session.status === "uploaded";
  if (!statusReady) {
    return false;
  }
  if (session.imports.length === 0) {
    return true;
  }
  return session.imports.some((history) => history.plugins.length > 0);
}

async function loadCache(targetPage = 1): Promise<void> {
  loading.value = true;
  try {
    const loaded = await api.cache.list({
      page: targetPage,
      page_size: PAGE_SIZE,
      status: statusFilter.value === "all" ? undefined : statusFilter.value,
      search: searchText.value.trim().length > 0 ? searchText.value.trim() : undefined,
    });
    report.value = loaded;
    page.value = loaded.page;
    total.value = loaded.total;
    hasMore.value = loaded.has_more;
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    loading.value = false;
  }
}

async function refresh(): Promise<void> {
  await loadCache(page.value);
}

// 打开再次导入弹窗：默认选中当前工作区或列表第一个工作区。
function openReimport(session: ImportSessionView): void {
  reimportTarget.value = session;
  const preferred = store.selectedWorkspaceId.value;
  const hasPreferred = workspaces.value.some((item) => item.workspace_id === preferred);
  reimportWorkspaceId.value = hasPreferred
    ? (preferred ?? "")
    : (workspaces.value[0]?.workspace_id ?? "");
}

function closeReimport(): void {
  if (reimportingId.value !== null) {
    return;
  }
  reimportTarget.value = null;
}

// 确认再次导入：准备暂存代码并提交到所选工作区。
async function confirmReimport(): Promise<void> {
  const session = reimportTarget.value;
  if (session === null || reimportingId.value !== null) {
    return;
  }
  if (reimportWorkspaceId.value.length === 0) {
    setNotice(t("globalCache.pickWorkspace"));
    return;
  }
  reimportingId.value = session.staging_id;
  try {
    await api.import.prepare({ staging_id: session.staging_id });
    const result = await api.import.commit({
      workspace_id: reimportWorkspaceId.value,
      staging_ids: [session.staging_id],
    });
    const outcome = result.outcomes[0];
    if (outcome === undefined || !outcome.ok) {
      setNotice(outcome?.error_message ?? t("globalCache.importFailed"));
      return;
    }
    reimportTarget.value = null;
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    await loadCache(page.value);
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    reimportingId.value = null;
  }
}

async function deleteSession(session: ImportSessionView): Promise<void> {
  if (deletingId.value !== null) {
    return;
  }
  deletingId.value = session.staging_id;
  try {
    await api.cache.clean({ staging_ids: [session.staging_id], clear_all: false });
    setNotice(t("globalCache.deletedNotice", { name: session.source_name }));
    await loadCache(page.value);
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    deletingId.value = null;
  }
}

function previousPage(): void {
  if (page.value <= 1 || loading.value) {
    return;
  }
  void loadCache(page.value - 1);
}

function nextPage(): void {
  if (!hasMore.value || loading.value) {
    return;
  }
  void loadCache(page.value + 1);
}

watch(statusFilter, () => {
  void loadCache(1);
});

watch(searchText, () => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
  }
  searchTimer = setTimeout(() => {
    searchTimer = null;
    void loadCache(1);
  }, 250);
});

useActivePage({ domain: "global", menu: "cache", refresh });
</script>

<template>
  <PageShell
    block="cogx-page-global-cache"
    :title="t('globalCache.title')"
    :description="t('globalCache.desc')"
  >
    <template #actions>
      <Button
        bem="cogx-page-global-cache__refresh-button"
        variant="outline"
        :loading="loading"
        @click="refresh"
      >
        {{ t("globalCache.refresh") }}
      </Button>
    </template>
    <SectionCard block="cogx-page-global-cache__summary-card">
      <div
        class="cogx-page-global-cache__summary flex flex-wrap items-center justify-between gap-3"
      >
        <div class="cogx-page-global-cache__summary-info flex min-w-0 flex-col gap-0.5">
          <span
            v-if="report !== null"
            class="cogx-page-global-cache__total text-sm font-medium text-foreground"
          >
            {{ t("globalCache.total", { size: formatBytes(totalBytes), count: report.total }) }}
          </span>
          <span v-else class="cogx-page-global-cache__unread text-sm text-muted-foreground">
            {{ t("globalCache.unread") }}
          </span>
          <span
            v-if="report !== null"
            class="cogx-page-global-cache__root cogx-selectable break-all text-xs text-muted-foreground"
          >
            {{ report.cache_root }}
          </span>
        </div>
      </div>
    </SectionCard>
    <SectionCard
      block="cogx-page-global-cache__launcher-card"
      :title="t('globalCache.launcherCacheTitle')"
    >
      <div
        class="cogx-page-global-cache__launcher flex flex-wrap items-center justify-between gap-3"
      >
        <div class="cogx-page-global-cache__launcher-info flex min-w-0 flex-col gap-0.5">
          <span
            class="cogx-page-global-cache__launcher-summary text-sm font-medium text-foreground"
          >
            {{
              t("globalCache.launcherCacheSummary", {
                count: launcherCache.count,
                size: formatBytes(launcherCache.size_bytes),
              })
            }}
          </span>
          <span class="cogx-page-global-cache__launcher-updated text-xs text-muted-foreground">
            {{ launcherCacheUpdatedText }}
          </span>
        </div>
        <Button
          variant="destructive"
          size="sm"
          bem="cogx-page-global-cache__launcher-clean-button"
          :loading="cleaningLaunchers"
          :disabled="launcherCache.size_bytes === 0"
          @click="cleanLauncherCache"
        >
          {{ t("globalCache.launcherCacheClean") }}
        </Button>
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-global-cache__filter-card">
      <div class="cogx-page-global-cache__filters flex flex-wrap items-center gap-2">
        <Select v-model="statusFilter">
          <SelectTrigger size="sm" class="w-40">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="status in STATUS_OPTIONS" :key="status" :value="status">
              {{ status === "all" ? t("globalCache.statusAll") : sessionStatusText(status) }}
            </SelectItem>
          </SelectContent>
        </Select>
        <Input
          v-model="searchText"
          class="cogx-page-global-cache__search max-w-xs flex-1"
          :placeholder="t('globalCache.searchPlaceholder')"
        />
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-global-cache__table-card">
      <div
        v-if="!loading && (report === null || report.items.length === 0)"
        class="cogx-page-global-cache__empty"
      >
        <EmptyState :title="t('globalCache.empty')" />
      </div>
      <div v-else class="cogx-page-global-cache__table-wrap overflow-x-auto">
        <table class="cogx-page-global-cache__table w-full min-w-[860px] border-collapse text-xs">
          <thead class="cogx-page-global-cache__table-head">
            <tr class="border-b border-border text-left text-muted-foreground">
              <th class="px-2 py-2 font-medium">{{ t("globalCache.colSource") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalCache.colType") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalCache.colStatus") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalCache.colSize") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalCache.colUpdated") }}</th>
              <th class="px-2 py-2 text-right font-medium">{{ t("globalCache.colActions") }}</th>
            </tr>
          </thead>
          <tbody class="cogx-page-global-cache__table-body">
            <tr
              v-for="session in report?.items ?? []"
              :key="session.staging_id"
              class="border-b border-border/50 last:border-b-0"
            >
              <td class="px-2 py-2 align-top">
                <div class="flex flex-col gap-0.5">
                  <span class="truncate font-medium text-foreground">{{
                    session.source_name
                  }}</span>
                  <span class="text-muted-foreground">{{ session.staging_id }}</span>
                  <span v-if="session.error" class="text-destructive">{{ session.error }}</span>
                </div>
              </td>
              <td class="px-2 py-2 align-top text-muted-foreground">{{ session.kind }}</td>
              <td class="px-2 py-2 align-top">
                <Badge variant="secondary">{{ sessionStatusText(session.status) }}</Badge>
              </td>
              <td class="px-2 py-2 align-top text-muted-foreground">
                {{ formatBytes(session.dir_bytes) }}
              </td>
              <td class="px-2 py-2 align-top text-muted-foreground">
                {{ formatTime(session.updated_at) }}
              </td>
              <td class="px-2 py-2 align-top">
                <div class="flex justify-end gap-1.5">
                  <Button
                    v-if="canReimport(session)"
                    variant="outline"
                    size="sm"
                    bem="cogx-page-global-cache__reimport-button"
                    :disabled="deletingId !== null"
                    @click="openReimport(session)"
                  >
                    {{ t("globalCache.reimport") }}
                  </Button>
                  <Button
                    variant="destructive"
                    size="sm"
                    bem="cogx-page-global-cache__delete-button"
                    :loading="deletingId === session.staging_id"
                    :disabled="deletingId !== null && deletingId !== session.staging_id"
                    @click="deleteSession(session)"
                  >
                    {{ t("globalCache.delete") }}
                  </Button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div
        v-if="total > 0"
        class="cogx-page-global-cache__pagination mt-3 flex items-center justify-between gap-2"
      >
        <span class="cogx-page-global-cache__page-summary text-xs text-muted-foreground">
          {{ t("globalCache.pageSummary", { page: page, pages: totalPages, total }) }}
        </span>
        <div class="flex items-center gap-1.5">
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-global-cache__prev-button"
            :disabled="page <= 1 || loading"
            @click="previousPage"
          >
            {{ t("globalCache.prevPage") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-global-cache__next-button"
            :disabled="!hasMore || loading"
            @click="nextPage"
          >
            {{ t("globalCache.nextPage") }}
          </Button>
        </div>
      </div>
    </SectionCard>
    <Dialog
      :open="reimportTarget !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            closeReimport();
          }
        }
      "
    >
      <DialogContent bem="cogx-page-global-cache__reimport-dialog" class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("globalCache.reimportDialogTitle") }}</DialogTitle>
          <DialogDescription>{{ t("globalCache.reimportDialogDesc") }}</DialogDescription>
        </DialogHeader>
        <div
          v-if="reimportTarget !== null"
          class="cogx-page-global-cache__reimport-info flex flex-col gap-1 rounded-md border border-border/70 bg-muted/20 p-3 text-xs"
        >
          <span class="text-foreground">{{
            t("globalCache.infoSource", { name: reimportTarget.source_name })
          }}</span>
          <span class="text-muted-foreground">{{
            t("globalCache.infoType", { kind: reimportTarget.kind })
          }}</span>
          <span class="text-muted-foreground">{{
            t("globalCache.infoSize", { size: formatBytes(reimportTarget.dir_bytes) })
          }}</span>
          <span class="text-muted-foreground">{{
            t("globalCache.infoStatus", { status: sessionStatusText(reimportTarget.status) })
          }}</span>
        </div>
        <div class="cogx-page-global-cache__reimport-field flex flex-col gap-1.5">
          <span class="text-xs text-muted-foreground">{{ t("globalCache.reimportTarget") }}</span>
          <Select v-model="reimportWorkspaceId">
            <SelectTrigger class="cogx-page-global-cache__reimport-workspace w-full">
              <SelectValue :placeholder="t('globalCache.pickWorkspacePlaceholder')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-if="workspaces.length === 0" value="__empty__" disabled>
                {{ t("common.noOptions") }}
              </SelectItem>
              <SelectItem
                v-for="item in workspaces"
                :key="item.workspace_id"
                :value="item.workspace_id"
              >
                {{ t("globalCache.importTo", { name: item.name, id: item.workspace_id }) }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <DialogFooter>
          <Button
            variant="outline"
            bem="cogx-page-global-cache__reimport-cancel-button"
            :disabled="reimportingId !== null"
            @click="closeReimport"
          >
            {{ t("globalCache.cancel") }}
          </Button>
          <Button
            bem="cogx-page-global-cache__reimport-confirm-button"
            :loading="reimportingId !== null"
            :disabled="workspaces.length === 0"
            @click="confirmReimport"
          >
            {{ t("globalCache.reimportConfirm") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </PageShell>
</template>
