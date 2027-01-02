<script setup lang="ts">
// CogX 工坊占位页：未开放功能统一标记开发中。

import { useI18n } from "vue-i18n";
import { PhPackage } from "@phosphor-icons/vue";
import { Badge } from "@src/components/ui/badge";
import PageShell from "@src/components/common/PageShell.vue";

const { t } = useI18n();
defineProps<{ title: string }>();
</script>

<template>
  <PageShell block="cogx-page-workshop-placeholder" :title="title">
    <div
      class="cogx-page-workshop-placeholder__empty flex flex-col items-center gap-3 py-10 text-center"
    >
      <PhPackage class="size-8 text-muted-foreground" aria-hidden="true" />
      <Badge variant="secondary">{{ t("workshopPlaceholder.badge") }}</Badge>
      <span class="text-xs text-muted-foreground">{{ t("workshopPlaceholder.desc") }}</span>
    </div>
  </PageShell>
</template>
