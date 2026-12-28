<script setup lang="ts">
// CogX 工坊 → 单个挂载源：只读展示源信息、插件/主题/UI 摘要，并提供改名、重扫、打开目录与移除。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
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

const props = defineProps<{ sourceId: string }>();
const { t } = useI18n();
const store = useControlStore();
const { mountSources } = store;
const notice = useToastNotice();
const actions = useMountSourceActions();
const search = ref("");
const titleDraft = ref("");
const savingName = ref(false);
const ready = ref(false);

const source = computed(
  () => mountSources.value.find((item) => item.source_id === props.sourceId) ?? null,
);
const filteredPlugins = computed(() => {
  const list = source.value?.plugins ?? [];
  const needle = search.value.trim().toLowerCase();
  if (needle.length === 0) {
    return list;
  }
  return list.filter((plugin) =>
    `${plugin.plugin_name} ${plugin.title} ${plugin.description}`.toLowerCase().includes(needle),
  );
});
const trimmedDraft = computed(() => titleDraft.value.trim());
const renameDisabled = computed(
  () =>
    savingName.value ||
    trimmedDraft.value.length === 0 ||
    trimmedDraft.value === (source.value?.title ?? "").trim(),
);

// 源名称变化时同步输入框草稿，避免刷新列表后输入框显示旧名称。
watch(
  () => source.value?.title ?? "",
  (title) => {
    titleDraft.value = title;
  },
  { immediate: true },
);

// 保存挂载源名称：只更新登记记录中的 title 字段。
async function saveName(): Promise<void> {
  if (source.value === null || renameDisabled.value) {
    return;
  }
  savingName.value = true;
  try {
    await store.client.api.source.mount.rename({
      source_id: source.value.source_id,
      title: trimmedDraft.value,
    });
    await store.refreshMountSources();
    notice.value = t("workshopMountSource.renameSaved");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    savingName.value = false;
  }
}

// 移除成功后回到挂载源列表页。
async function handleConfirmRemove(): Promise<void> {
  const removed = await actions.confirmRemove();
  if (removed) {
    store.selectMenu("mount");
  }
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
    block="cogx-page-workshop-mount-source"
    :title="source?.title ?? source?.path ?? sourceId"
    :description="t('workshopMountSource.desc')"
  >
    <SectionCard v-if="!ready" block="cogx-page-workshop-mount-source__loading-card">
      <div
        class="cogx-page-workshop-mount-source__loading flex min-h-24 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
    </SectionCard>
    <SectionCard v-else-if="source === null" block="cogx-page-workshop-mount-source__missing-card">
      <EmptyState :title="t('workshopMountSource.missing')" />
    </SectionCard>
    <template v-else>
      <SectionCard block="cogx-page-workshop-mount-source__info-card">
        <div class="cogx-page-workshop-mount-source__info flex flex-col gap-3">
          <div
            class="cogx-page-workshop-mount-source__info-header flex flex-wrap items-start justify-between gap-2"
          >
            <div class="cogx-page-workshop-mount-source__info-main flex min-w-0 flex-col gap-1">
              <div
                class="cogx-page-workshop-mount-source__info-title-row flex flex-wrap items-center gap-2"
              >
                <span
                  class="cogx-page-workshop-mount-source__info-title break-all text-base font-semibold text-foreground"
                >
                  {{ source.title }}
                </span>
                <Badge :variant="source.available ? 'secondary' : 'destructive'">
                  {{
                    source.available ? t("workshopMount.available") : t("workshopMount.unavailable")
                  }}
                </Badge>
              </div>
              <span
                class="cogx-page-workshop-mount-source__info-counts text-xs text-muted-foreground"
              >
                {{
                  t("workshopMountSource.counts", {
                    plugins: source.plugins.length,
                    uis: source.uis.length,
                    themes: source.themes.length,
                  })
                }}
              </span>
            </div>
            <div
              class="cogx-page-workshop-mount-source__info-actions flex flex-wrap items-center gap-2"
            >
              <Button
                variant="outline"
                size="sm"
                bem="cogx-page-workshop-mount-source__rescan-button"
                :loading="actions.rescanningId.value === source.source_id"
                @click="actions.rescan(source.source_id)"
              >
                {{ t("workshopMount.rescan") }}
              </Button>
              <Button
                variant="outline"
                size="sm"
                bem="cogx-page-workshop-mount-source__open-dir-button"
                :loading="actions.openingId.value === source.source_id"
                @click="actions.openDir(source)"
              >
                {{ t("workshopMountSource.openDir") }}
              </Button>
              <Button
                variant="destructive"
                size="sm"
                bem="cogx-page-workshop-mount-source__remove-button"
                :disabled="actions.removing.value"
                @click="actions.askRemove(source)"
              >
                {{ t("workshopMount.removeAction") }}
              </Button>
            </div>
          </div>
          <div
            class="cogx-page-workshop-mount-source__rename-row flex flex-wrap items-end gap-2 rounded-md border border-border/60 bg-muted/30 p-3"
          >
            <div
              class="cogx-page-workshop-mount-source__rename-field flex min-w-48 flex-1 flex-col gap-1"
            >
              <span
                class="cogx-page-workshop-mount-source__rename-label text-xs font-medium text-foreground"
              >
                {{ t("workshopMountSource.titleLabel") }}
              </span>
              <Input
                v-model="titleDraft"
                maxlength="80"
                :placeholder="t('workshopMountSource.renamePlaceholder')"
                :disabled="savingName"
                @keydown.enter.prevent="saveName"
              />
            </div>
            <Button
              size="sm"
              bem="cogx-page-workshop-mount-source__rename-button"
              :loading="savingName"
              :disabled="renameDisabled"
              @click="saveName"
            >
              {{ t("workshopMountSource.renameSave") }}
            </Button>
          </div>
          <div class="cogx-page-workshop-mount-source__meta-grid grid gap-2 text-xs sm:grid-cols-2">
            <div class="cogx-page-workshop-mount-source__meta-item flex flex-col gap-0.5">
              <span class="cogx-page-workshop-mount-source__meta-label text-muted-foreground">{{
                t("workshopMountSource.sourceIdLabel")
              }}</span>
              <span
                class="cogx-page-workshop-mount-source__meta-value cogx-selectable break-all text-foreground"
              >
                {{ source.source_id }}
              </span>
            </div>
            <div class="cogx-page-workshop-mount-source__meta-item flex flex-col gap-0.5">
              <span class="cogx-page-workshop-mount-source__meta-label text-muted-foreground">{{
                t("workshopMountSource.statusLabel")
              }}</span>
              <span class="cogx-page-workshop-mount-source__meta-value text-foreground">
                {{
                  source.available ? t("workshopMount.available") : t("workshopMount.unavailable")
                }}
              </span>
            </div>
            <div
              class="cogx-page-workshop-mount-source__meta-item flex flex-col gap-0.5 sm:col-span-2"
            >
              <span class="cogx-page-workshop-mount-source__meta-label text-muted-foreground">{{
                t("workshopMountSource.diskPathLabel")
              }}</span>
              <span
                class="cogx-page-workshop-mount-source__meta-value cogx-selectable break-all text-foreground"
              >
                {{ source.path }}
              </span>
            </div>
            <div class="cogx-page-workshop-mount-source__meta-item flex flex-col gap-0.5">
              <span class="cogx-page-workshop-mount-source__meta-label text-muted-foreground">{{
                t("workshopMountSource.createdAt", { time: formatTime(source.created_at) })
              }}</span>
            </div>
            <div class="cogx-page-workshop-mount-source__meta-item flex flex-col gap-0.5">
              <span class="cogx-page-workshop-mount-source__meta-label text-muted-foreground">{{
                t("workshopMountSource.updatedAt", { time: formatTime(source.updated_at) })
              }}</span>
            </div>
          </div>
        </div>
      </SectionCard>
      <SectionCard
        block="cogx-page-workshop-mount-source__plugins-card"
        :title="t('workshopMountSource.pluginsTitle')"
        :description="t('workshopMountSource.total', { count: source.plugins.length })"
      >
        <Input
          v-model="search"
          class="max-w-sm"
          :placeholder="t('workshopMountSource.searchPlaceholder')"
        />
        <EmptyState v-if="filteredPlugins.length === 0" :title="t('workshopMountSource.empty')" />
        <div v-else class="cogx-page-workshop-mount-source__plugin-list grid gap-2 sm:grid-cols-2">
          <Card
            v-for="plugin in filteredPlugins"
            :key="plugin.plugin_name"
            bem="cogx-page-workshop-mount-source__plugin-card"
            class="gap-0 border-border/70 bg-card/80 py-4"
          >
            <CardContent class="flex flex-col gap-1.5 px-4">
              <div
                class="cogx-page-workshop-mount-source__plugin-header flex flex-wrap items-center gap-2"
              >
                <span
                  class="cogx-page-workshop-mount-source__plugin-title truncate text-sm font-medium text-foreground"
                >
                  {{ plugin.title }}
                </span>
                <Badge variant="outline">v{{ plugin.version }}</Badge>
              </div>
              <span
                class="cogx-page-workshop-mount-source__plugin-name text-xs text-muted-foreground"
              >
                {{ plugin.plugin_name }}
              </span>
              <p
                v-if="plugin.description"
                class="cogx-page-workshop-mount-source__plugin-desc text-xs text-muted-foreground"
              >
                {{ plugin.description }}
              </p>
            </CardContent>
          </Card>
        </div>
      </SectionCard>
      <SectionCard
        block="cogx-page-workshop-mount-source__themes-card"
        :title="t('workshopMountSource.themesTitle')"
      >
        <EmptyState
          v-if="source.themes.length === 0"
          :title="t('workshopMountSource.themesEmpty')"
        />
        <div v-else class="cogx-page-workshop-mount-source__theme-list grid gap-2 sm:grid-cols-2">
          <Card
            v-for="theme in source.themes"
            :key="theme.theme_name"
            bem="cogx-page-workshop-mount-source__theme-card"
            class="gap-0 border-border/70 bg-card/80 py-4"
          >
            <CardContent class="flex flex-col gap-1.5 px-4">
              <div
                class="cogx-page-workshop-mount-source__theme-header flex flex-wrap items-center gap-2"
              >
                <span
                  class="cogx-page-workshop-mount-source__theme-title truncate text-sm font-medium text-foreground"
                >
                  {{ theme.title }}
                </span>
                <Badge variant="outline">v{{ theme.version }}</Badge>
              </div>
              <span
                class="cogx-page-workshop-mount-source__theme-name text-xs text-muted-foreground"
              >
                {{ theme.theme_name }}
              </span>
              <p
                v-if="theme.description"
                class="cogx-page-workshop-mount-source__theme-desc text-xs text-muted-foreground"
              >
                {{ theme.description }}
              </p>
            </CardContent>
          </Card>
        </div>
      </SectionCard>
      <SectionCard
        block="cogx-page-workshop-mount-source__uis-card"
        :title="t('workshopMountSource.uisTitle')"
      >
        <EmptyState v-if="source.uis.length === 0" :title="t('workshopMountSource.uisEmpty')" />
        <div v-else class="cogx-page-workshop-mount-source__ui-list grid gap-2 sm:grid-cols-2">
          <Card
            v-for="ui in source.uis"
            :key="ui.ui_name"
            bem="cogx-page-workshop-mount-source__ui-card"
            class="gap-0 border-border/70 bg-card/80 py-4"
          >
            <CardContent class="flex flex-col gap-1.5 px-4">
              <div
                class="cogx-page-workshop-mount-source__ui-header flex flex-wrap items-center gap-2"
              >
                <span
                  class="cogx-page-workshop-mount-source__ui-title truncate text-sm font-medium text-foreground"
                >
                  {{ ui.title }}
                </span>
                <Badge variant="outline">v{{ ui.version }}</Badge>
              </div>
              <span class="cogx-page-workshop-mount-source__ui-name text-xs text-muted-foreground">
                {{ ui.ui_name }}
              </span>
              <p
                v-if="ui.description"
                class="cogx-page-workshop-mount-source__ui-desc text-xs text-muted-foreground"
              >
                {{ ui.description }}
              </p>
            </CardContent>
          </Card>
        </div>
      </SectionCard>
    </template>
    <MountSourceRemoveDialog
      :source="actions.pendingRemove.value"
      :running="actions.pendingRunning.value"
      :loading-running="actions.loadingRunning.value"
      :terminating-all="actions.terminatingAll.value"
      :removing="actions.removing.value"
      @close="actions.closeRemoveDialog"
      @terminate="actions.terminateAllRunning"
      @confirm="handleConfirmRemove"
    />
  </PageShell>
</template>
