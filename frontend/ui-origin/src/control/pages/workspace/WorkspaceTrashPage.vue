<script setup lang="ts">
// 工作区 → 工作区回收站：软删除文件列表、原路复原、彻底删除与清空。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { TrashEntryView } from "@cogx/shared/types/TrashEntryView";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/ui-api";
import { formatBytes, formatTime } from "@src/ui/format";
import { Button } from "@src/components/ui/button";
import { Item } from "@src/components/ui/item";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId } = store;

const PAGE_SIZE = 50;
const entries = ref<TrashEntryView[]>([]);
const warnBytes = ref(0);
const loading = ref(false);
const page = ref(1);
const total = ref(0);
const totalBytes = ref(0);
const hasMore = ref(false);
const pendingAction = ref<{ kind: "purge"; entry: TrashEntryView } | { kind: "empty" } | null>(
  null,
);
const sizeBytes = computed(() => totalBytes.value);

// 加载回收站条目：reset 为 true 时重载第一页，否则追加下一页；排序、分页与总占用统计均在 Rust 端完成。
async function load(reset: boolean): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    entries.value = [];
    total.value = 0;
    totalBytes.value = 0;
    hasMore.value = false;
    return;
  }
  if (loading.value && !reset) {
    return;
  }
  loading.value = true;
  try {
    const targetPage = reset ? 1 : page.value + 1;
    const result = await api.trash.list({
      workspace_id: workspaceId,
      page: targetPage,
      page_size: PAGE_SIZE,
    });
    entries.value = reset ? result.entries : [...entries.value, ...result.entries];
    page.value = result.page;
    total.value = result.total;
    totalBytes.value = result.total_bytes;
    warnBytes.value = result.warn_bytes;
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

const { notice, busy, run } = usePageNotice(refresh);

function restore(entry: TrashEntryView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.trash.restore({ workspace_id: workspaceId, trash_name: entry.trash_name }),
    t("workspaceTrash.restoredNotice", { path: entry.original_path }),
  );
}

function askPurge(entry: TrashEntryView): void {
  pendingAction.value = { kind: "purge", entry };
}

function askEmpty(): void {
  if (total.value === 0) {
    return;
  }
  pendingAction.value = { kind: "empty" };
}

const confirmDescription = computed(() => {
  const action = pendingAction.value;
  if (action === null) {
    return "";
  }
  if (action.kind === "purge") {
    return t("workspaceTrash.confirmPurge", { path: action.entry.original_path });
  }
  return t("workspaceTrash.confirmEmpty", { size: formatBytes(sizeBytes.value) });
});

function confirmPending(): void {
  const action = pendingAction.value;
  pendingAction.value = null;
  const workspaceId = selectedWorkspaceId.value;
  if (action === null || workspaceId === null) {
    return;
  }
  if (action.kind === "purge") {
    void run(
      () =>
        api.trash
          .purge({ workspace_id: workspaceId, trash_name: action.entry.trash_name })
          .then(() => undefined),
      t("workspaceTrash.purgedNotice", { path: action.entry.original_path }),
    );
    return;
  }
  void run(async () => {
    const result = await api.trash.empty({ workspace_id: workspaceId });
    notice.value = t("workspaceTrash.emptiedNotice", { count: result.removed });
  });
}

useActivePage({
  domain: "workspace",
  menu: "trash",
  refresh,
});
</script>

<template>
  <PageShell :title="t('workspaceTrash.title')" :description="t('workspaceTrash.desc')">
    <template #actions>
      <span
        class="text-xs"
        :class="
          sizeBytes >= warnBytes && warnBytes > 0 ? 'text-destructive' : 'text-muted-foreground'
        "
      >
        {{ t("workspaceTrash.usage", { size: formatBytes(sizeBytes) }) }}
      </span>
      <Button variant="destructive" :disabled="busy || total === 0" @click="askEmpty">
        {{ t("workspaceTrash.emptyAll") }}
      </Button>
    </template>
    <SectionCard>
      <p v-if="loading && entries.length === 0" class="text-sm text-muted-foreground">
        {{ t("workspaceTrash.loading") }}
      </p>
      <EmptyState v-else-if="!loading && total === 0" :title="t('workspaceTrash.empty')" />
      <div v-else class="flex flex-col gap-2">
        <Item
          v-for="entry in entries"
          :key="entry.trash_name"
          variant="muted"
          size="sm"
          class="justify-between gap-2"
        >
          <div class="min-w-0">
            <p class="truncate text-sm font-medium text-foreground">{{ entry.original_path }}</p>
            <p class="truncate text-xs text-muted-foreground">
              {{
                t("workspaceTrash.entryMeta", {
                  kind: entry.is_directory
                    ? t("workspaceTrash.kindDirectory")
                    : t("workspaceTrash.kindFile"),
                  size: formatBytes(entry.size_bytes),
                  time: formatTime(entry.deleted_at),
                  name: entry.trash_name,
                })
              }}
            </p>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" :disabled="busy" @click="restore(entry)">
              {{ t("workspaceTrash.restore") }}
            </Button>
            <Button variant="destructive" size="sm" :disabled="busy" @click="askPurge(entry)">
              {{ t("workspaceTrash.purge") }}
            </Button>
          </div>
        </Item>
      </div>
      <div v-if="total > 0" class="flex items-center justify-between gap-2">
        <span class="text-xs text-muted-foreground">
          {{ t("workspaceTrash.shown", { count: entries.length, total }) }}
        </span>
        <Button v-if="hasMore" variant="outline" size="sm" :loading="loading" @click="load(false)">
          {{ t("workspaceTrash.loadMore") }}
        </Button>
      </div>
    </SectionCard>
    <ConfirmDialog
      :open="pendingAction !== null"
      :title="
        pendingAction?.kind === 'empty' ? t('workspaceTrash.emptyAll') : t('workspaceTrash.purge')
      "
      :description="confirmDescription"
      :confirm-text="
        pendingAction?.kind === 'empty' ? t('workspaceTrash.emptyAll') : t('workspaceTrash.purge')
      "
      :cancel-text="t('common.cancel')"
      destructive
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
