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
import { Spinner } from "@src/components/ui/spinner";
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
const ready = ref(false);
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

onMounted(async () => {
  try {
    await store.refreshMountSources();
  } finally {
    ready.value = true;
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-workshop-mount"
    :title="t('workshopMount.title')"
    :description="t('workshopMount.desc')"
  >
    <SectionCard block="cogx-page-workshop-mount__register-card">
      <div class="cogx-page-workshop-mount__register-row flex flex-wrap items-center gap-2">
        <Input
          class="min-w-64 flex-1"
          :placeholder="t('workshopMount.pathPlaceholder')"
          :model-value="pathValue"
          :disabled="registering"
          @update:model-value="pathValue = String($event)"
        />
        <Button
          variant="outline"
          bem="cogx-page-workshop-mount__choose-dir-button"
          :loading="picking"
          @click="pickDirectory"
        >
          {{ t("workshopMount.chooseDir") }}
        </Button>
        <Button
          bem="cogx-page-workshop-mount__register-button"
          :loading="registering"
          :disabled="pathValue.trim().length === 0"
          @click="register"
        >
          {{ t("workshopMount.registerAction") }}
        </Button>
      </div>
    </SectionCard>
    <SectionCard
      block="cogx-page-workshop-mount__registered-card"
      :title="t('workshopMount.registeredTitle')"
    >
      <div
        v-if="!ready"
        class="cogx-page-workshop-mount__loading flex min-h-24 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <EmptyState v-else-if="sources.length === 0" :title="t('workshopMount.empty')" />
      <div v-else class="cogx-page-workshop-mount__list flex flex-col gap-2">
        <Card
          v-for="source in sources"
          :key="source.source_id"
          bem="cogx-page-workshop-mount__source-card"
          class="gap-0 bg-muted/30 py-4"
        >
          <CardContent class="flex flex-col gap-3 px-4">
            <div
              class="cogx-page-workshop-mount__source-header flex flex-wrap items-start justify-between gap-2"
            >
              <div class="cogx-page-workshop-mount__source-info flex min-w-0 flex-col gap-1">
                <div
                  class="cogx-page-workshop-mount__source-title-row flex flex-wrap items-center gap-2"
                >
                  <span
                    class="cogx-page-workshop-mount__source-title truncate text-sm font-semibold text-foreground"
                  >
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
                <span
                  class="cogx-page-workshop-mount__source-path cogx-selectable break-all text-xs text-muted-foreground"
                >
                  {{ t("workshopMount.diskPathLabel") }}：{{ source.path }}
                </span>
                <span
                  class="cogx-page-workshop-mount__source-id cogx-selectable break-all text-xs text-muted-foreground"
                >
                  {{ t("workshopMount.sourceIdLabel") }}：{{ source.source_id }}
                </span>
              </div>
              <Button
                variant="outline"
                size="sm"
                bem="cogx-page-workshop-mount__detail-button"
                @click="openDetail(source)"
              >
                {{ t("workshopMount.viewDetail") }}
              </Button>
            </div>
            <div
              class="cogx-page-workshop-mount__source-meta flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground"
            >
              <span class="cogx-page-workshop-mount__source-meta-counts text-foreground/80">
                {{
                  t("workshopMount.counts", {
                    plugins: source.plugins.length,
                    uis: source.uis.length,
                    themes: source.themes.length,
                  })
                }}
              </span>
              <span class="cogx-page-workshop-mount__source-meta-updated">{{
                t("workshopMount.updatedAt", { time: formatTime(source.updated_at) })
              }}</span>
              <span class="cogx-page-workshop-mount__source-meta-created">{{
                t("workshopMount.createdAt", { time: formatTime(source.created_at) })
              }}</span>
            </div>
            <div class="cogx-page-workshop-mount__source-actions flex flex-wrap items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                bem="cogx-page-workshop-mount__rescan-button"
                :loading="actions.rescanningId.value === source.source_id"
                @click="actions.rescan(source.source_id)"
              >
                {{ t("workshopMount.rescan") }}
              </Button>
              <Button
                variant="outline"
                size="sm"
                bem="cogx-page-workshop-mount__open-dir-button"
                :loading="actions.openingId.value === source.source_id"
                @click="actions.openDir(source)"
              >
                {{ t("workshopMount.openDir") }}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                bem="cogx-page-workshop-mount__toggle-plugins-button"
                @click="toggleExpanded(source.source_id)"
              >
                <PhCaretDown
                  class="cogx-page-workshop-mount__toggle-icon size-3.5 transition-transform"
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
                bem="cogx-page-workshop-mount__remove-button"
                :disabled="actions.removing.value"
                @click="actions.askRemove(source)"
              >
                {{ t("workshopMount.removeAction") }}
              </Button>
            </div>
            <div
              v-if="isExpanded(source.source_id)"
              class="cogx-page-workshop-mount__plugin-panel flex flex-col gap-0.5 border-t border-border/60 pt-2"
            >
              <span
                v-if="source.plugins.length === 0"
                class="cogx-page-workshop-mount__plugin-empty text-xs text-muted-foreground"
              >
                {{ t("workshopMount.noPlugins") }}
              </span>
              <span
                v-for="plugin in source.plugins"
                :key="plugin.plugin_name"
                class="cogx-page-workshop-mount__plugin-item text-xs text-foreground"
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
