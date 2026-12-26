<script setup lang="ts">
// CogX 工坊 → 挂载源：选择本地目录登记、扫描、重扫与移除。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const sources = ref<MountSourceView[]>([]);
const pathValue = useDraft("mount.pathValue", "");
const notice = useToastNotice();
const picking = ref(false);
const registering = ref(false);
const rescanningId = ref<string | null>(null);
const removing = ref(false);
const pendingRemove = ref<MountSourceView | null>(null);

async function loadSources(): Promise<void> {
  try {
    const result = await api.source.mount.list();
    sources.value = result.sources;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function pickDirectory(): Promise<void> {
  if (picking.value) {
    return;
  }
  picking.value = true;
  try {
    const result = await api.dialog.pick_directory({ title: t("workshopMount.pickDirTitle") });
    const selected = result.path;
    if (selected !== null && selected.length > 0) {
      pathValue.value = selected;
      notice.value = null;
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    picking.value = false;
  }
}

async function register(): Promise<void> {
  if (registering.value) {
    return;
  }
  if (pathValue.value.trim().length === 0) {
    notice.value = t("workshopMount.noticeNoPath");
    return;
  }
  registering.value = true;
  try {
    const result = await api.source.mount.register({ path: pathValue.value.trim() });
    pathValue.value = "";
    await loadSources();
    notice.value = t("workshopMount.registered", {
      id: result.source.source_id,
      count: result.source.plugins.length,
    });
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    registering.value = false;
  }
}

async function rescan(sourceId: string): Promise<void> {
  if (rescanningId.value !== null) {
    return;
  }
  rescanningId.value = sourceId;
  try {
    const result = await api.source.mount.rescan({ source_id: sourceId });
    await loadSources();
    notice.value = t("workshopMount.rescanned", {
      id: sourceId,
      count: result.source.plugins.length,
    });
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    rescanningId.value = null;
  }
}

function askRemove(source: MountSourceView): void {
  if (removing.value) {
    return;
  }
  pendingRemove.value = source;
}

async function confirmRemove(): Promise<void> {
  const source = pendingRemove.value;
  pendingRemove.value = null;
  if (source === null || removing.value) {
    return;
  }
  removing.value = true;
  try {
    await api.source.mount.remove({ source_id: source.source_id });
    await loadSources();
    notice.value = t("workshopMount.removed", { id: source.source_id });
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    removing.value = false;
  }
}

onMounted(() => {
  void loadSources();
});
</script>

<template>
  <PageShell :title="t('workshopMount.title')" :description="t('workshopMount.desc')">
    <SectionCard>
      <div class="flex flex-wrap items-center gap-2">
        <Input
          class="min-w-64 flex-1"
          readonly
          :placeholder="t('workshopMount.pathPlaceholder')"
          :model-value="pathValue"
        />
        <Button variant="outline" :loading="picking" @click="pickDirectory">
          {{ picking ? t("workshopMount.choosing") : t("workshopMount.chooseDir") }}
        </Button>
        <Button :loading="registering" @click="register">
          {{ t("workshopMount.registerAction") }}
        </Button>
      </div>
    </SectionCard>
    <SectionCard>
      <EmptyState v-if="sources.length === 0" :title="t('workshopMount.empty')" />
      <div v-else class="flex flex-col gap-2">
        <Card v-for="source in sources" :key="source.source_id" class="gap-0 bg-muted/30 py-4">
          <CardContent class="flex flex-col gap-2 px-4">
            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="flex min-w-0 flex-col gap-0.5">
                <span class="truncate text-sm font-medium text-foreground">{{
                  source.source_id
                }}</span>
                <span class="cogx-selectable break-all text-xs text-muted-foreground">{{
                  source.path
                }}</span>
              </div>
              <Badge :variant="source.available ? 'secondary' : 'destructive'">
                {{
                  source.available ? t("workshopMount.available") : t("workshopMount.unavailable")
                }}
              </Badge>
            </div>
            <p class="text-xs text-muted-foreground">
              {{
                t("workshopMount.summary", {
                  count: source.plugins.length,
                  time: formatTime(source.updated_at),
                })
              }}
            </p>
            <div v-if="source.plugins.length > 0" class="flex flex-col gap-0.5">
              <span
                v-for="plugin in source.plugins"
                :key="plugin.plugin_name"
                class="text-xs text-foreground"
              >
                {{ plugin.plugin_name }} · {{ plugin.title }} · v{{ plugin.version }}
              </span>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                :loading="rescanningId === source.source_id"
                @click="rescan(source.source_id)"
              >
                {{ t("workshopMount.rescan") }}
              </Button>
              <Button
                variant="destructive"
                size="sm"
                :disabled="removing"
                @click="askRemove(source)"
              >
                {{ t("workshopMount.removeAction") }}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
    <ConfirmDialog
      :open="pendingRemove !== null"
      :title="t('workshopMount.removeAction')"
      :description="
        pendingRemove !== null ? t('workshopMount.confirmRemove', { path: pendingRemove.path }) : ''
      "
      :confirm-text="t('workshopMount.removeAction')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingRemove = null;
          }
        }
      "
      @confirm="confirmRemove"
    />
  </PageShell>
</template>
