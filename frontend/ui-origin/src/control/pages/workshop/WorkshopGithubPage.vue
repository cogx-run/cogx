<script setup lang="ts">
// CogX 工坊 → 登记 Github 源：按登记挂载源的页面结构，输入仓库地址登记并列出已登记源卡片。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { errorDetail } from "@cogx/ui-api";
import type { WorkshopGithubSourceView } from "@cogx/shared/types/WorkshopGithubSourceView";
import { useControlStore } from "@src/control/context";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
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
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const sources = computed(() => store.githubSources.value);

const repo = useDraft("workshopGithubRegister.repo", "");
const repoError = ref("");
const error = ref("");
const submitting = ref(false);
const ready = ref(false);
const pendingUnregister = ref<WorkshopGithubSourceView | null>(null);
const unregistering = ref(false);

async function register(): Promise<void> {
  if (submitting.value) {
    return;
  }
  repoError.value = "";
  error.value = "";
  if (repo.value.trim().length === 0) {
    repoError.value = t("workshopGithub.repoRequired");
    return;
  }
  submitting.value = true;
  try {
    await api.workshop.source_register({ repo: repo.value.trim() });
    repo.value = "";
    await store.refreshGithubSources();
    showToast(t("workshopPublish.sourceRegistered"), "success");
  } catch (caught) {
    error.value = errorDetail(caught);
  } finally {
    submitting.value = false;
  }
}

function openDetail(source: WorkshopGithubSourceView): void {
  store.selectMenu(`github:${source.source_id}`);
}

async function confirmUnregister(): Promise<void> {
  const target = pendingUnregister.value;
  if (target === null || unregistering.value) {
    return;
  }
  unregistering.value = true;
  try {
    await api.workshop.source_unregister({ source_id: target.source_id });
    await store.refreshGithubSources();
    pendingUnregister.value = null;
    showToast(t("workshopGithub.unregisterDone"), "success");
  } catch (caught) {
    showToast(errorDetail(caught), "error");
  } finally {
    unregistering.value = false;
  }
}

onMounted(async () => {
  try {
    await store.refreshGithubSources();
  } finally {
    ready.value = true;
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-workshop-github"
    :title="t('workshopNav.registerGithub')"
    :description="t('workshopGithub.registerDesc')"
  >
    <SectionCard block="cogx-page-workshop-github__register-card">
      <div class="cogx-page-workshop-github__register-row flex flex-wrap items-center gap-2">
        <Input
          v-model="repo"
          class="cogx-page-workshop-github__repo-input min-w-64 flex-1"
          :placeholder="t('workshopPublish.sourceRepoPlaceholder')"
          :disabled="submitting"
          @keyup.enter="register"
        />
        <Button
          bem="cogx-page-workshop-github__register-button"
          :loading="submitting"
          :disabled="repo.trim().length === 0"
          @click="register"
        >
          {{ t("workshopGithub.registerSubmit") }}
        </Button>
      </div>
      <span v-if="repoError.length > 0" class="text-xs text-destructive">{{ repoError }}</span>
      <pre
        v-if="error.length > 0"
        class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
        >{{ error }}</pre>
    </SectionCard>

    <SectionCard
      block="cogx-page-workshop-github__registered-card"
      :title="t('workshopGithub.registeredList')"
    >
      <div
        v-if="!ready"
        class="cogx-page-workshop-github__loading flex min-h-24 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <EmptyState v-else-if="sources.length === 0" :title="t('workshopGithub.empty')" />
      <div v-else class="cogx-page-workshop-github__list flex flex-col gap-2">
        <Card
          v-for="source in sources"
          :key="source.source_id"
          bem="cogx-page-workshop-github__source-card"
          class="gap-0 bg-muted/30 py-4"
        >
          <CardContent class="flex flex-col gap-3 px-4">
            <div
              class="cogx-page-workshop-github__source-header flex flex-wrap items-start justify-between gap-2"
            >
              <div class="cogx-page-workshop-github__source-info flex min-w-0 flex-col gap-1">
                <span
                  class="cogx-page-workshop-github__source-title truncate text-sm font-semibold text-foreground"
                >
                  {{ source.title }}
                </span>
                <span
                  class="cogx-page-workshop-github__source-repo cogx-selectable break-all text-xs text-muted-foreground"
                >
                  {{ t("workshopGithub.repoLabel") }}：{{ source.repo }}
                </span>
              </div>
              <Button
                variant="outline"
                size="sm"
                bem="cogx-page-workshop-github__detail-button"
                @click="openDetail(source)"
              >
                {{ t("workshopGithub.viewDetail") }}
              </Button>
            </div>
            <div
              class="cogx-page-workshop-github__source-meta flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground"
            >
              <span class="text-foreground/80">
                {{ t("workshopGithub.entryCount", { count: source.entry_count }) }}
              </span>
              <span>
                {{
                  t("workshopGithub.updatedAt", {
                    time: source.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
                  })
                }}
              </span>
            </div>
            <div
              class="cogx-page-workshop-github__source-actions flex flex-wrap items-center gap-2"
            >
              <Button
                variant="destructive"
                size="sm"
                bem="cogx-page-workshop-github__unregister-button"
                @click="pendingUnregister = source"
              >
                {{ t("workshopGithub.unregisterAction") }}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </SectionCard>

    <AlertDialog
      :open="pendingUnregister !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingUnregister = null;
          }
        }
      "
    >
      <AlertDialogContent class="sm:max-w-md">
        <AlertDialogHeader>
          <AlertDialogTitle>{{ t("workshopGithub.unregisterTitle") }}</AlertDialogTitle>
          <AlertDialogDescription>
            {{
              pendingUnregister !== null
                ? t("workshopGithub.unregisterConfirm", { title: pendingUnregister.title })
                : t("workshopGithub.unregisterDesc")
            }}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter class="gap-2">
          <AlertDialogCancel :disabled="unregistering">
            {{ t("workshopGithub.unregisterCancel") }}
          </AlertDialogCancel>
          <AlertDialogAction :disabled="unregistering" @click.prevent="confirmUnregister">
            {{ t("workshopGithub.unregisterAction") }}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  </PageShell>
</template>
