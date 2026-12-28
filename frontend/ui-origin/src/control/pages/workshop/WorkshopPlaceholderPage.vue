<script setup lang="ts">
// CogX 工坊占位页：未开放功能统一标记实现中。

import { useI18n } from "vue-i18n";
import { PhPackage } from "@phosphor-icons/vue";
import { Badge } from "@src/components/ui/badge";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@src/components/ui/empty";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
defineProps<{ title: string }>();
</script>

<template>
  <PageShell
    block="cogx-page-workshop-placeholder"
    :title="title"
    :description="t('workshopPlaceholder.desc')"
  >
    <SectionCard block="cogx-page-workshop-placeholder__empty-card">
      <Empty class="border border-dashed border-border py-10 md:py-10">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <PhPackage />
          </EmptyMedia>
          <EmptyTitle class="text-sm font-medium">
            <Badge variant="secondary">{{ t("workshopPlaceholder.badge") }}</Badge>
          </EmptyTitle>
          <EmptyDescription>{{ t("workshopPlaceholder.desc") }}</EmptyDescription>
        </EmptyHeader>
      </Empty>
    </SectionCard>
  </PageShell>
</template>
