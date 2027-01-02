<script setup lang="ts">
// CogX 工坊 → 登记 Github 源：展示已登记 GitHub 源列表，并提供同款建源登记表单。

import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import WorkshopPublishSourcePanel from "@src/control/components/WorkshopPublishSourcePanel.vue";
import { useControlStore } from "@src/control/context";

const { t } = useI18n();
const store = useControlStore();
const sources = computed(() => store.githubSources.value);

function openSource(sourceId: string): void {
  store.selectMenu(`github:${sourceId}`);
}

onMounted(() => {
  void store.refreshGithubSources();
});
</script>

<template>
  <PageShell
    block="cogx-page-workshop-github"
    :title="t('workshopNav.registerGithub')"
    :description="t('workshopGithub.registerDesc')"
  >
    <SectionCard
      block="cogx-page-workshop-github__list-card"
      :title="t('workshopGithub.registeredList')"
    >
      <span
        v-if="sources.length === 0"
        class="cogx-page-workshop-github__empty text-xs text-muted-foreground"
      >
        {{ t("workshopGithub.empty") }}
      </span>
      <div v-else class="cogx-page-workshop-github__list flex flex-col divide-y divide-border/50">
        <button
          v-for="source in sources"
          :key="source.source_id"
          type="button"
          class="cogx-page-workshop-github__row flex w-full flex-wrap items-center justify-between gap-2 py-2 text-left"
          @click="openSource(source.source_id)"
        >
          <span class="flex min-w-0 flex-col">
            <span class="truncate text-sm font-medium">{{ source.title }}</span>
            <span class="truncate text-xs text-muted-foreground">{{ source.repo }}</span>
          </span>
          <span class="text-xs text-muted-foreground">
            {{ t("workshopGithub.entryCount", { count: source.entry_count }) }}
          </span>
        </button>
      </div>
    </SectionCard>
    <WorkshopPublishSourcePanel github-only />
  </PageShell>
</template>
