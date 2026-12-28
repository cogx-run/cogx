<script setup lang="ts">
// CogX 工坊 → 本地源（挂载源）：选择或手动填写目录登记，展示已登记挂载源的完整信息与操作。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { useMountSourceActions } from "@src/control/composables/useMountSourceActions";
import { errorMessage } from "@cogx/ui-api";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import MountSourceRemoveDialog from "@src/control/components/MountSourceRemoveDialog.vue";
import { PhCaretDown } from "@phosphor-icons/vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { mountSources: sources } = store;
const actions = useMountSourceActions();

const pathValue = useDraft("mount.pathValue", "");
const notice = useToastNotice();
const picking = ref(false);
const registering = ref(false);
const expandedIds = ref<string[]>([]);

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
    await store.refreshMountSources();
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    registering.value = false;
  }
}

// 展开或收起单个挂载源的插件列表。
function toggleExpanded(sourceId: string): void {
  if (expandedIds.value.includes(sourceId)) {
    expandedIds.value = expandedIds.value.filter((id) => id !== sourceId);
    return;
  }
  expandedIds.value = [...expandedIds.value, sourceId];
}

// 单个挂载源的插件列表是否展开。
function isExpanded(sourceId: string): boolean {
  return expandedIds.value.includes(sourceId);
}

// 跳转到挂载源详情页面。
function openDetail(source: MountSourceView): void {
  store.selectMenu(`mount:${source.source_id}`);
}

onMounted(() => {
  void store.refreshMountSources();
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
          <CardContent class="flex flex-col gap-3 px-4">
            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="flex min-w-0 flex-col gap-1">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="truncate text-sm font-semibold text-foreground">
                    {{ source.title }}
                  </span>
                  <Badge :variant="source.available ? 'secondary' : 'destructive'">
                    {{
                      source.available
                        ? t("workshopMount.available")
                        : t("workshopMount.unavailable")
                    }}
                  </Badge>
                </div>
                <span class="cogx-selectable break-all text-xs text-muted-foreground">
                  {{ t("workshopMount.diskPathLabel") }}：{{ source.path }}
                </span>
                <span class="cogx-selectable break-all text-xs text-muted-foreground">
                  {{ t("workshopMount.sourceIdLabel") }}：{{ source.source_id }}
                </span>
              </div>
              <Button variant="outline" size="sm" @click="openDetail(source)">
                {{ t("workshopMount.viewDetail") }}
              </Button>
            </div>
            <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
              <span class="text-foreground/80">
                {{
                  t("workshopMount.counts", {
                    plugins: source.plugins.length,
                    uis: source.uis.length,
                    themes: source.themes.length,
                  })
                }}
              </span>
              <span>{{
                t("workshopMount.updatedAt", { time: formatTime(source.updated_at) })
              }}</span>
              <span>{{
                t("workshopMount.createdAt", { time: formatTime(source.created_at) })
              }}</span>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                :loading="actions.rescanningId.value === source.source_id"
                @click="actions.rescan(source.source_id)"
              >
                {{ t("workshopMount.rescan") }}
              </Button>
              <Button
                variant="outline"
                size="sm"
                :loading="actions.openingId.value === source.source_id"
                @click="actions.openDir(source)"
              >
                {{ t("workshopMount.openDir") }}
              </Button>
              <Button variant="ghost" size="sm" @click="toggleExpanded(source.source_id)">
                <PhCaretDown
                  class="size-3.5 transition-transform"
                  :class="{ 'rotate-180': isExpanded(source.source_id) }"
                  aria-hidden="true"
                />
                {{
                  isExpanded(source.source_id)
                    ? t("workshopMount.pluginsToggleHide")
                    : t("workshopMount.pluginsToggleShow", { count: source.plugins.length })
                }}
              </Button>
              <Button
                variant="destructive"
                size="sm"
                :disabled="actions.removing.value"
                @click="actions.askRemove(source)"
              >
                {{ t("workshopMount.removeAction") }}
              </Button>
            </div>
            <div
              v-if="isExpanded(source.source_id)"
              class="flex flex-col gap-0.5 border-t border-border/60 pt-2"
            >
              <span v-if="source.plugins.length === 0" class="text-xs text-muted-foreground">
                {{ t("workshopMount.noPlugins") }}
              </span>
              <span
                v-for="plugin in source.plugins"
                :key="plugin.plugin_name"
                class="text-xs text-foreground"
              >
                {{ plugin.plugin_name }} · {{ plugin.title }} · v{{ plugin.version }}
              </span>
            </div>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
    <MountSourceRemoveDialog
      :source="actions.pendingRemove.value"
      :running="actions.pendingRunning.value"
      :loading-running="actions.loadingRunning.value"
      :terminating-all="actions.terminatingAll.value"
      :removing="actions.removing.value"
      @close="actions.closeRemoveDialog"
      @terminate="actions.terminateAllRunning"
      @confirm="actions.confirmRemove"
    />
  </PageShell>
</template>
