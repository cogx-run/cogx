<script setup lang="ts">
// Github 源详情面板：展示源信息、可点击的完整仓库地址、插件卡片列表与 README.md 渲染。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { WorkshopGithubSourceDetailResult } from "@cogx/shared/types/WorkshopGithubSourceDetailResult";
import { errorDetail } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Spinner } from "@src/components/ui/spinner";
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
import EmptyState from "@src/components/common/EmptyState.vue";
import ReadmePanel from "@src/components/common/ReadmePanel.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const props = defineProps<{ sourceId: string }>();
const emit = defineEmits<{ (event: "unregistered", sourceId: string): void }>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const loading = ref(false);
const detail = ref<WorkshopGithubSourceDetailResult | null>(null);
const loadError = ref("");
const cancelOpen = ref(false);
const unregistering = ref(false);
const openingRepo = ref(false);

const repoUrl = computed(() => {
  const repo = detail.value?.source.repo ?? "";
  return repo.length > 0 ? `https://github.com/${repo}` : "";
});
const readmeModel = computed<PluginReadme | null>(() => {
  const content = detail.value?.readme ?? "";
  if (content.trim().length === 0) {
    return null;
  }
  return { format: "markdown", content };
});

// 拉取远程最新清单与 README；刷新失败保留旧详情避免布局闪烁。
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

// 打开仓库主页：由宿主调用系统默认浏览器，保证地址完整可点击。
async function openRepo(): Promise<void> {
  if (openingRepo.value) {
    return;
  }
  openingRepo.value = true;
  try {
    await api.workshop.open_source_repo({ source_id: props.sourceId });
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    openingRepo.value = false;
  }
}

// 取消登记：只删本地登记记录并通知父级把标签切到下一个源。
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
    emit("unregistered", props.sourceId);
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    unregistering.value = false;
  }
}

watch(
  () => props.sourceId,
  () => {
    detail.value = null;
    loadError.value = "";
    void load();
  },
  { immediate: true },
);
</script>

<template>
  <div class="cogx-github-source-detail flex flex-col gap-4">
    <div
      v-if="loading && detail === null"
      class="cogx-github-source-detail__loading flex min-h-24 items-center justify-center"
    >
      <Spinner class="size-5 text-muted-foreground" />
    </div>
    <div
      v-else-if="detail === null && loadError.length > 0"
      class="cogx-github-source-detail__error flex flex-col items-start gap-2"
    >
      <pre class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive">{{
        loadError
      }}</pre>
      <Button variant="outline" size="sm" :loading="loading" @click="load">
        {{ t("workshopGithub.refresh") }}
      </Button>
    </div>
    <template v-else-if="detail !== null">
      <SectionCard block="cogx-github-source-detail__info-card">
        <div class="cogx-github-source-detail__info flex flex-col gap-3">
          <div
            class="cogx-github-source-detail__info-header flex flex-wrap items-start justify-between gap-2"
          >
            <div class="cogx-github-source-detail__info-main flex min-w-0 flex-col gap-1">
              <span
                class="cogx-github-source-detail__info-title break-all text-base font-semibold text-foreground"
              >
                {{ detail.source.title }}
              </span>
              <span
                v-if="detail.source.description.length > 0"
                class="cogx-github-source-detail__info-desc text-xs text-muted-foreground"
              >
                {{ detail.source.description }}
              </span>
            </div>
            <div class="cogx-github-source-detail__info-actions flex flex-wrap items-center gap-2">
              <Button variant="outline" size="sm" :loading="loading" @click="load">
                {{ t("workshopGithub.refresh") }}
              </Button>
              <Button
                variant="destructive"
                size="sm"
                bem="cogx-github-source-detail__unregister-button"
                :disabled="unregistering"
                @click="cancelOpen = true"
              >
                {{ t("workshopGithub.unregisterAction") }}
              </Button>
            </div>
          </div>
          <div
            class="cogx-github-source-detail__repo-row flex flex-wrap items-center gap-2 text-xs"
          >
            <span class="cogx-github-source-detail__repo-label text-muted-foreground">
              {{ t("workshopGithub.repoAddressLabel") }}
            </span>
            <button
              type="button"
              class="cogx-github-source-detail__repo-link cogx-selectable break-all text-left font-medium text-primary underline underline-offset-2 hover:opacity-80"
              :disabled="repoUrl.length === 0"
              @click="openRepo"
            >
              {{ repoUrl }}
            </button>
          </div>
          <div
            class="cogx-github-source-detail__meta flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground"
          >
            <span v-if="detail.source.author.length > 0">
              {{ t("workshopGithub.authorLabel") }}：{{ detail.source.author }}
            </span>
            <span class="text-foreground/80">
              {{ t("workshopGithub.entryCount", { count: detail.entries.length }) }}
            </span>
            <span>
              {{
                t("workshopGithub.updatedAt", {
                  time: detail.source.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
                })
              }}
            </span>
            <span class="cogx-selectable">{{ detail.source.source_id }}</span>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        block="cogx-github-source-detail__entries-card"
        :title="t('workshopGithub.entriesTitle')"
        :description="t('workshopGithub.entriesCount', { count: detail.entries.length })"
      >
        <EmptyState v-if="detail.entries.length === 0" :title="t('workshopGithub.detailEmpty')" />
        <div v-else class="cogx-github-source-detail__entry-list grid gap-2 sm:grid-cols-2">
          <Card
            v-for="entry in detail.entries"
            :key="`${entry.kind}:${entry.id}`"
            bem="cogx-github-source-detail__entry-card"
            class="gap-0 border-border/70 bg-card/80 py-4"
          >
            <CardContent class="flex flex-col gap-1.5 px-4">
              <div
                class="cogx-github-source-detail__entry-header flex flex-wrap items-center gap-2"
              >
                <span
                  class="cogx-github-source-detail__entry-title truncate text-sm font-medium text-foreground"
                >
                  {{ entry.title || entry.id }}
                </span>
                <Badge variant="outline">v{{ entry.version }}</Badge>
                <Badge v-if="entry.kind !== 'plugin'" variant="secondary">
                  {{ entry.kind }}
                </Badge>
              </div>
              <span class="cogx-github-source-detail__entry-name text-xs text-muted-foreground">
                {{ entry.id }}
              </span>
              <p
                v-if="entry.description.length > 0"
                class="cogx-github-source-detail__entry-desc text-xs text-muted-foreground"
              >
                {{ entry.description }}
              </p>
              <div
                v-if="entry.keywords.length > 0"
                class="cogx-github-source-detail__entry-keywords flex flex-wrap gap-1"
              >
                <Badge v-for="keyword in entry.keywords" :key="keyword" variant="outline">
                  {{ keyword }}
                </Badge>
              </div>
            </CardContent>
          </Card>
        </div>
      </SectionCard>

      <SectionCard
        block="cogx-github-source-detail__readme-card"
        :title="t('workshopGithub.readmeTitle')"
      >
        <ReadmePanel v-if="readmeModel !== null" :readme="readmeModel" />
        <EmptyState v-else :title="t('workshopGithub.readmeEmpty')" />
      </SectionCard>
    </template>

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
  </div>
</template>
