<script setup lang="ts">
// CogX 工坊 → 本地源（挂载源）：选择或手动填写目录登记、扫描、重扫、打开目录与移除（需先终止该源全部运行插件）。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { mountSources: sources } = store;

const pathValue = useDraft("mount.pathValue", "");
const notice = useToastNotice();
const picking = ref(false);
const registering = ref(false);
const rescanningId = ref<string | null>(null);
const openingId = ref<string | null>(null);
const removing = ref(false);
const pendingRemove = ref<MountSourceView | null>(null);
const pendingRunning = ref<Array<{ workspace_id: string; plugin: RunningPluginView }>>([]);
const loadingRunning = ref(false);
const terminatingAll = ref(false);

async function loadSources(): Promise<void> {
  await store.refreshMountSources();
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
    await api.source.mount.register({ path: pathValue.value.trim() });
    pathValue.value = "";
    await loadSources();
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
    await api.source.mount.rescan({ source_id: sourceId });
    await loadSources();
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    rescanningId.value = null;
  }
}

async function openDir(source: MountSourceView): Promise<void> {
  if (openingId.value !== null) {
    return;
  }
  openingId.value = source.source_id;
  try {
    await api.source.mount.open_dir({ source_id: source.source_id });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    openingId.value = null;
  }
}

// 收集全部工作区中属于该挂载源的运行中插件。
async function loadRunningForSource(source: MountSourceView): Promise<void> {
  loadingRunning.value = true;
  try {
    const prefix = `${source.source_id}.`;
    const found: Array<{ workspace_id: string; plugin: RunningPluginView }> = [];
    for (const workspace of store.workspaces.value) {
      const result = await api.plugin.runtime.list({
        workspace_id: workspace.workspace_id,
        page_size: 200,
      });
      for (const plugin of result.instances) {
        if (plugin.plugin_id.startsWith(prefix)) {
          found.push({ workspace_id: workspace.workspace_id, plugin });
        }
      }
    }
    pendingRunning.value = found;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loadingRunning.value = false;
  }
}

async function askRemove(source: MountSourceView): Promise<void> {
  if (removing.value) {
    return;
  }
  pendingRemove.value = source;
  pendingRunning.value = [];
  await loadRunningForSource(source);
}

// 全部终止该源下正在运行的插件，全部结束后才允许确认取消登记。
async function terminateAllRunning(): Promise<void> {
  const source = pendingRemove.value;
  if (source === null || terminatingAll.value) {
    return;
  }
  terminatingAll.value = true;
  try {
    for (const item of pendingRunning.value) {
      await api.plugin.close({
        workspace_id: item.workspace_id,
        plugin_id: item.plugin.plugin_id,
      });
    }
    await loadRunningForSource(source);
    await store.refreshPlugins();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    terminatingAll.value = false;
  }
}

async function confirmRemove(): Promise<void> {
  const source = pendingRemove.value;
  if (source === null || removing.value || pendingRunning.value.length > 0) {
    return;
  }
  removing.value = true;
  try {
    await api.source.mount.remove({ source_id: source.source_id });
    pendingRemove.value = null;
    await loadSources();
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    removing.value = false;
  }
}

function closeRemoveDialog(): void {
  if (removing.value) {
    return;
  }
  pendingRemove.value = null;
  pendingRunning.value = [];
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
          :placeholder="t('workshopMount.pathPlaceholder')"
          :model-value="pathValue"
          :disabled="registering"
          @update:model-value="pathValue = String($event)"
        />
        <Button variant="outline" :loading="picking" @click="pickDirectory">
          {{ picking ? t("workshopMount.choosing") : t("workshopMount.chooseDir") }}
        </Button>
        <Button :loading="registering" :disabled="pathValue.trim().length === 0" @click="register">
          {{ t("workshopMount.registerAction") }}
        </Button>
      </div>
    </SectionCard>
    <SectionCard :title="t('workshopMount.registeredTitle')">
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
                variant="outline"
                size="sm"
                :loading="openingId === source.source_id"
                @click="openDir(source)"
              >
                {{ t("workshopMount.openDir") }}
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
    <Dialog
      :open="pendingRemove !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            closeRemoveDialog();
          }
        }
      "
    >
      <DialogContent class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("workshopMount.removeAction") }}</DialogTitle>
          <DialogDescription class="cogx-selectable break-all">
            {{
              pendingRemove !== null
                ? t("workshopMount.confirmRemove", { path: pendingRemove.path })
                : ""
            }}
          </DialogDescription>
        </DialogHeader>
        <div class="flex flex-col gap-2">
          <p class="text-xs font-medium text-foreground">{{ t("workshopMount.runningTitle") }}</p>
          <p v-if="loadingRunning" class="text-xs text-muted-foreground">
            {{ t("workshopMount.runningLoading") }}
          </p>
          <p v-else-if="pendingRunning.length === 0" class="text-xs text-muted-foreground">
            {{ t("workshopMount.noRunning") }}
          </p>
          <div v-else class="flex max-h-40 flex-col gap-1 overflow-y-auto">
            <span
              v-for="item in pendingRunning"
              :key="`${item.workspace_id}-${item.plugin.plugin_id}`"
              class="text-xs text-foreground"
            >
              {{ item.plugin.title }}（{{ item.plugin.plugin_id }}）
            </span>
          </div>
          <Button
            v-if="pendingRunning.length > 0 || loadingRunning"
            variant="destructive"
            size="sm"
            :loading="terminatingAll"
            :disabled="loadingRunning"
            @click="terminateAllRunning"
          >
            {{ t("workshopMount.terminateAll") }}
          </Button>
        </div>
        <DialogFooter class="gap-2">
          <Button variant="outline" :disabled="removing" @click="closeRemoveDialog">
            {{ t("common.cancel") }}
          </Button>
          <Button
            variant="destructive"
            :loading="removing"
            :disabled="pendingRunning.length > 0 || loadingRunning"
            @click="confirmRemove"
          >
            {{ t("workshopMount.confirmRemoveAction") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </PageShell>
</template>
