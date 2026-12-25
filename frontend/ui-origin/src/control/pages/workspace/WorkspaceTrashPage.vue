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
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId } = store;

const entries = ref<TrashEntryView[]>([]);
const warnBytes = ref(0);
const loading = ref(false);
const pendingAction = ref<{ kind: "purge"; entry: TrashEntryView } | { kind: "empty" } | null>(
  null,
);
const sizeBytes = computed(() => {
  return entries.value.reduce((sum, entry) => sum + entry.size_bytes, 0);
});

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    entries.value = [];
    return;
  }
  loading.value = true;
  try {
    const result = await api.trash.list({ workspace_id: workspaceId });
    entries.value = result.entries;
    warnBytes.value = result.warn_bytes;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

const { notice, run } = usePageNotice(refresh);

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
  if (entries.value.length === 0) {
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
      <Button variant="destructive" :disabled="entries.length === 0" @click="askEmpty">
        {{ t("workspaceTrash.emptyAll") }}
      </Button>
    </template>
    <p v-if="notice !== null" class="text-sm text-muted-foreground">{{ notice }}</p>
    <SectionCard>
      <p v-if="loading" class="text-sm text-muted-foreground">{{ t("workspaceTrash.loading") }}</p>
      <p v-else-if="entries.length === 0" class="py-6 text-center text-sm text-muted-foreground">
        {{ t("workspaceTrash.empty") }}
      </p>
      <div v-else class="flex flex-col gap-2">
        <div
          v-for="entry in entries"
          :key="entry.trash_name"
          class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-muted/30 p-3"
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
            <Button variant="outline" size="sm" @click="restore(entry)">
              {{ t("workspaceTrash.restore") }}
            </Button>
            <Button variant="destructive" size="sm" @click="askPurge(entry)">
              {{ t("workspaceTrash.purge") }}
            </Button>
          </div>
        </div>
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
