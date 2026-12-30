<script setup lang="ts">
// 全局管理 → 界面 → 标签页管理：功能占位页，统一标记实现中。

import { useI18n } from "vue-i18n";
import { PhTabs } from "@phosphor-icons/vue";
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
</script>

<template>
  <PageShell
    block="cogx-page-global-tabs"
    :title="t('globalTabs.title')"
    :description="t('globalTabs.desc')"
  >
    <SectionCard block="cogx-page-global-tabs__placeholder-card">
      <Empty class="border border-dashed border-border py-10 md:py-10">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <PhTabs />
          </EmptyMedia>
          <EmptyTitle class="text-sm font-medium">
            <Badge variant="secondary">{{ t("globalTabs.badge") }}</Badge>
          </EmptyTitle>
          <EmptyDescription>{{ t("globalTabs.placeholder") }}</EmptyDescription>
        </EmptyHeader>
      </Empty>
    </SectionCard>
  </PageShell>
</template>
