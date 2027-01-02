<script setup lang="ts">
// CogX 工坊 → 挂载源：标签页切换各挂载源，右上角弹窗登记；标签下展示源信息与插件卡片。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import { useControlStore } from "@src/control/context";
import { useMountSourceActions } from "@src/control/composables/useMountSourceActions";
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
import MountSourceRegisterDialog from "@src/control/components/MountSourceRegisterDialog.vue";

const { t } = useI18n();
const store = useControlStore();
const { mountSources: sources } = store;
const actions = useMountSourceActions();

const ready = ref(false);
const registerOpen = ref(false);
const selectedId = ref("");
const search = ref("");

const selectedSource = computed<MountSourceView | null>(
  () => sources.value.find((item) => item.source_id === selectedId.value) ?? null,
);
const filteredPlugins = computed(() => {
  const list = selectedSource.value?.plugins ?? [];
  const needle = search.value.trim().toLowerCase();
  if (needle.length === 0) {
    return list;
  }
  return list.filter((plugin) =>
    `${plugin.plugin_name} ${plugin.title} ${plugin.description}`.toLowerCase().includes(needle),
  );
});

// 挂载源列表变化时保持选中项有效：当前项被移除则回落到第一个标签。
watch(
  sources,
  (list) => {
    if (list.some((item) => item.source_id === selectedId.value)) {
      return;
    }
    selectedId.value = list[0]?.source_id ?? "";
  },
  { immediate: true },
);

function selectTab(sourceId: string): void {
  selectedId.value = sourceId;
  search.value = "";
}

// 登记成功后自动切到新标签。
function handleRegistered(source: MountSourceView): void {
  selectedId.value = source.source_id;
  search.value = "";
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
    <template #actions>
      <Button bem="cogx-page-workshop-mount__register-open-button" @click="registerOpen = true">
        {{ t("workshopMount.registerAction") }}
      </Button>
    </template>

    <div
      v-if="!ready"
      class="cogx-page-workshop-mount__loading flex min-h-24 items-center justify-center"
    >
      <Spinner class="size-5 text-muted-foreground" />
    </div>
    <EmptyState
      v-else-if="sources.length === 0"
      :title="t('workshopMount.empty')"
      :description="t('workshopMount.emptyDesc')"
    />
    <template v-else>
      <div class="cogx-page-workshop-mount__tabs flex flex-wrap gap-1 border-b border-border pb-2">
        <Button
          v-for="source in sources"
          :key="source.source_id"
          variant="ghost"
          bem="cogx-page-workshop-mount__tab"
          :class="selectedId === source.source_id ? 'bg-primary/10 text-primary' : ''"
          :aria-pressed="selectedId === source.source_id"
          @click="selectTab(source.source_id)"
        >
          {{ source.title }}
        </Button>
      </div>

      <template v-if="selectedSource !== null">
        <SectionCard block="cogx-page-workshop-mount__info-card">
          <div class="cogx-page-workshop-mount__info flex flex-col gap-3">
            <div
              class="cogx-page-workshop-mount__info-header flex flex-wrap items-start justify-between gap-2"
            >
              <div class="cogx-page-workshop-mount__info-main flex min-w-0 flex-col gap-1">
                <div
                  class="cogx-page-workshop-mount__info-title-row flex flex-wrap items-center gap-2"
                >
                  <span
                    class="cogx-page-workshop-mount__info-title break-all text-base font-semibold text-foreground"
                  >
                    {{ selectedSource.title }}
                  </span>
                  <Badge :variant="selectedSource.available ? 'secondary' : 'destructive'">
                    {{
                      selectedSource.available
                        ? t("workshopMount.available")
                        : t("workshopMount.unavailable")
                    }}
                  </Badge>
                </div>
                <span class="cogx-page-workshop-mount__info-counts text-xs text-muted-foreground">
                  {{
                    t("workshopMount.counts", {
                      plugins: selectedSource.plugins.length,
                      uis: selectedSource.uis.length,
                      themes: selectedSource.themes.length,
                    })
                  }}
                </span>
              </div>
              <div class="cogx-page-workshop-mount__info-actions flex flex-wrap items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  bem="cogx-page-workshop-mount__rescan-button"
                  :loading="actions.rescanningId.value === selectedSource.source_id"
                  @click="actions.rescan(selectedSource.source_id)"
                >
                  {{ t("workshopMount.rescan") }}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  bem="cogx-page-workshop-mount__open-dir-button"
                  :loading="actions.openingId.value === selectedSource.source_id"
                  @click="actions.openDir(selectedSource)"
                >
                  {{ t("workshopMount.openDir") }}
                </Button>
                <Button
                  variant="destructive"
                  size="sm"
                  bem="cogx-page-workshop-mount__remove-button"
                  :disabled="actions.removing.value"
                  @click="actions.askRemove(selectedSource)"
                >
                  {{ t("workshopMount.removeAction") }}
                </Button>
              </div>
            </div>
            <div class="cogx-page-workshop-mount__meta-grid grid gap-2 text-xs sm:grid-cols-2">
              <div class="cogx-page-workshop-mount__meta-item flex flex-col gap-0.5 sm:col-span-2">
                <span class="cogx-page-workshop-mount__meta-label text-muted-foreground">{{
                  t("workshopMountSource.diskPathLabel")
                }}</span>
                <span
                  class="cogx-page-workshop-mount__meta-value cogx-selectable break-all text-foreground"
                >
                  {{ selectedSource.path }}
                </span>
              </div>
              <div class="cogx-page-workshop-mount__meta-item flex flex-col gap-0.5">
                <span class="cogx-page-workshop-mount__meta-label text-muted-foreground">{{
                  t("workshopMountSource.sourceIdLabel")
                }}</span>
                <span
                  class="cogx-page-workshop-mount__meta-value cogx-selectable break-all text-foreground"
                >
                  {{ selectedSource.source_id }}
                </span>
              </div>
              <div class="cogx-page-workshop-mount__meta-item flex flex-col gap-0.5">
                <span class="cogx-page-workshop-mount__meta-label text-muted-foreground">
                  {{
                    t("workshopMountSource.createdAt", {
                      time: formatTime(selectedSource.created_at),
                    })
                  }}
                </span>
                <span class="cogx-page-workshop-mount__meta-label text-muted-foreground">
                  {{
                    t("workshopMountSource.updatedAt", {
                      time: formatTime(selectedSource.updated_at),
                    })
                  }}
                </span>
              </div>
            </div>
          </div>
        </SectionCard>

        <SectionCard
          block="cogx-page-workshop-mount__plugins-card"
          :title="t('workshopMountSource.pluginsTitle')"
          :description="t('workshopMountSource.total', { count: selectedSource.plugins.length })"
        >
          <Input
            v-model="search"
            class="max-w-sm"
            :placeholder="t('workshopMountSource.searchPlaceholder')"
          />
          <EmptyState v-if="filteredPlugins.length === 0" :title="t('workshopMountSource.empty')" />
          <div v-else class="cogx-page-workshop-mount__plugin-list grid gap-2 sm:grid-cols-2">
            <Card
              v-for="plugin in filteredPlugins"
              :key="plugin.plugin_name"
              bem="cogx-page-workshop-mount__plugin-card"
              class="gap-0 border-border/70 bg-card/80 py-4"
            >
              <CardContent class="flex flex-col gap-1.5 px-4">
                <div
                  class="cogx-page-workshop-mount__plugin-header flex flex-wrap items-center gap-2"
                >
                  <span
                    class="cogx-page-workshop-mount__plugin-title truncate text-sm font-medium text-foreground"
                  >
                    {{ plugin.title }}
                  </span>
                  <Badge variant="outline">v{{ plugin.version }}</Badge>
                </div>
                <span class="cogx-page-workshop-mount__plugin-name text-xs text-muted-foreground">
                  {{ plugin.plugin_name }}
                </span>
                <p
                  v-if="plugin.description"
                  class="cogx-page-workshop-mount__plugin-desc text-xs text-muted-foreground"
                >
                  {{ plugin.description }}
                </p>
              </CardContent>
            </Card>
          </div>
        </SectionCard>
      </template>
    </template>

    <MountSourceRegisterDialog v-model:open="registerOpen" @registered="handleRegistered" />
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
