<script setup lang="ts">
// CogX 工坊 → GitHub 源详情：读取远程最新 cogx-source.json 并展示条目列表。

import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorDetail } from "@cogx/ui-api";
import type { WorkshopGithubSourceDetailResult } from "@cogx/shared/types/WorkshopGithubSourceDetailResult";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import { useControlStore } from "@src/control/context";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@src/components/ui/alert-dialog";
import { Spinner } from "@src/components/ui/spinner";

const props = defineProps<{ sourceId: string }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const loading = ref(false);
const detail = ref<WorkshopGithubSourceDetailResult | null>(null);
const loadError = ref("");
const cancelOpen = ref(false);
const unregistering = ref(false);

// 取消登记：只删本地登记记录并返回登记页，远程仓库与缓存保持不动。
async function unregister(): Promise<void> {
  if (unregistering.value) {
    return;
  }
  unregistering.value = true;
  try {
    await api.workshop.source_unregister({ source_id: props.sourceId });
    await store.refreshGithubSources();
    cancelOpen.value = false;
    showToast(t("workshopGithub.unregisterDone"), "success");
    store.selectMenu("github:register");
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    unregistering.value = false;
  }
}

async function load(): Promise<void> {
  if (props.sourceId.length === 0) {
    return;
  }
  loading.value = true;
  loadError.value = "";
  try {
    detail.value = await api.workshop.github_source_detail({ source_id: props.sourceId });
    await store.refreshGithubSources();
  } catch (error) {
    loadError.value = errorDetail(error);
    showToast(loadError.value, "error");
  } finally {
    loading.value = false;
  }
}

watch(
  () => props.sourceId,
  () => {
    detail.value = null;
    void load();
  },
  { immediate: true },
);
</script>

<template>
  <PageShell
    block="cogx-page-workshop-github-source"
    :title="detail?.source.title ?? t('workshopNav.github')"
    :description="detail?.source.repo ?? ''"
  >
    <SectionCard block="cogx-page-workshop-github-source__entries-card">
      <div
        class="cogx-page-workshop-github-source__toolbar flex flex-wrap items-center justify-between gap-2"
      >
        <span class="text-xs text-muted-foreground">
          {{
            detail !== null
              ? t("workshopGithub.sourceMeta", {
                  repo: detail.source.repo,
                  count: detail.entries.length,
                  time: detail.source.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
                })
              : ""
          }}
        </span>
        <div class="cogx-page-workshop-github-source__actions flex items-center gap-2">
          <Button variant="outline" size="sm" :loading="loading" @click="load">
            {{ t("workshopGithub.refresh") }}
          </Button>
          <Button
            variant="destructive"
            size="sm"
            bem="cogx-page-workshop-github-source__unregister-button"
            @click="cancelOpen = true"
          >
            {{ t("workshopGithub.unregisterAction") }}
          </Button>
        </div>
      </div>
      <div
        v-if="loading && detail === null"
        class="cogx-page-workshop-github-source__loading flex min-h-20 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <pre
        v-else-if="loadError.length > 0"
        class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
        >{{ loadError }}</pre>
      <span
        v-else-if="detail !== null && detail.entries.length === 0"
        class="cogx-page-workshop-github-source__empty text-xs text-muted-foreground"
      >
        {{ t("workshopGithub.detailEmpty") }}
      </span>
      <div
        v-else-if="detail !== null"
        class="cogx-page-workshop-github-source__entries flex flex-col divide-y divide-border/50"
      >
        <div
          v-for="entry in detail.entries"
          :key="`${entry.kind}:${entry.id}`"
          class="cogx-page-workshop-github-source__entry flex flex-col gap-1 py-2.5"
        >
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-sm font-medium">{{ entry.title }}</span>
            <Badge variant="secondary">{{ entry.version }}</Badge>
            <Badge variant="outline">{{ entry.kind }}</Badge>
            <span class="text-xs text-muted-foreground">{{ entry.id }}</span>
          </div>
          <span v-if="entry.description.length > 0" class="text-xs text-muted-foreground">
            {{ entry.description }}
          </span>
          <span class="cogx-selectable break-all text-xs text-muted-foreground">
            {{ entry.url }}
          </span>
          <span class="cogx-selectable break-all text-xs text-muted-foreground">
            sha256: {{ entry.sha256 }}
          </span>
        </div>
      </div>
    </SectionCard>
    <AlertDialog
      :open="cancelOpen"
      @update:open="
        (open: boolean) => {
          if (!open) {
            cancelOpen = false;
          }
        }
      "
    >
      <AlertDialogContent class="sm:max-w-md">
        <AlertDialogHeader>
          <AlertDialogTitle>{{ t("workshopGithub.unregisterTitle") }}</AlertDialogTitle>
          <AlertDialogDescription>
            {{ t("workshopGithub.unregisterDesc") }}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter class="gap-2">
          <AlertDialogCancel :disabled="unregistering">
            {{ t("workshopGithub.unregisterCancel") }}
          </AlertDialogCancel>
          <AlertDialogAction :disabled="unregistering" @click.prevent="unregister">
            {{ t("workshopGithub.unregisterAction") }}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  </PageShell>
</template>
