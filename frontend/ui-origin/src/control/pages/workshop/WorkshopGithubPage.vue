<script setup lang="ts">
// CogX 工坊 → Github 源：标签页切换已登记源，右上角弹窗登记；标签下展示源详情、插件卡片与 README。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { WorkshopSourceTestResult } from "@cogx/shared/types/WorkshopSourceTestResult";
import { useControlStore } from "@src/control/context";
import { Button } from "@src/components/ui/button";
import { Spinner } from "@src/components/ui/spinner";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import GithubSourceRegisterDialog from "@src/control/components/GithubSourceRegisterDialog.vue";
import GithubSourceDetailPanel from "@src/control/components/GithubSourceDetailPanel.vue";

const { t } = useI18n();
const store = useControlStore();
const sources = computed(() => store.githubSources.value);

const ready = ref(false);
const registerOpen = ref(false);
const selectedId = ref("");

// 源列表变化时保持当前标签有效：被取消登记后回落到第一个源。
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

// 登记成功后切到新登记源标签。
function handleRegistered(result: WorkshopSourceTestResult): void {
  selectedId.value = result.source_id;
  registerOpen.value = false;
}

function handleUnregistered(sourceId: string): void {
  if (selectedId.value === sourceId) {
    selectedId.value = "";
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
    :title="t('workshopGithub.pageTitle')"
    :description="t('workshopGithub.pageDesc')"
  >
    <template #actions>
      <Button bem="cogx-page-workshop-github__register-open-button" @click="registerOpen = true">
        {{ t("workshopGithub.registerAction") }}
      </Button>
    </template>

    <div
      v-if="!ready"
      class="cogx-page-workshop-github__loading flex min-h-24 items-center justify-center"
    >
      <Spinner class="size-5 text-muted-foreground" />
    </div>
    <EmptyState
      v-else-if="sources.length === 0"
      :title="t('workshopGithub.empty')"
      :description="t('workshopGithub.emptyDesc')"
    />
    <template v-else>
      <div class="cogx-page-workshop-github__tabs flex flex-wrap gap-1 border-b border-border pb-2">
        <Button
          v-for="source in sources"
          :key="source.source_id"
          variant="ghost"
          bem="cogx-page-workshop-github__tab"
          :class="selectedId === source.source_id ? 'bg-primary/10 text-primary' : ''"
          :aria-pressed="selectedId === source.source_id"
          @click="selectedId = source.source_id"
        >
          {{ source.title.trim().length > 0 ? source.title : source.repo }}
        </Button>
      </div>
      <GithubSourceDetailPanel
        v-if="selectedId.length > 0"
        :source-id="selectedId"
        @unregistered="handleUnregistered"
      />
    </template>

    <GithubSourceRegisterDialog v-model:open="registerOpen" @registered="handleRegistered" />
  </PageShell>
</template>
