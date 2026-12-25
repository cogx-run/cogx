<script setup lang="ts">
// CogX 工坊占位页：未开放功能统一标记实现中。

import { useI18n } from "vue-i18n";
import { PhPackage } from "@phosphor-icons/vue";
import { Badge } from "@src/components/ui/badge";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
defineProps<{ title: string }>();
</script>

<template>
  <PageShell :title="title">
    <SectionCard>
      <div class="flex flex-col items-center gap-3 py-10 text-center">
        <span
          class="flex size-10 items-center justify-center rounded-lg bg-muted text-muted-foreground"
        >
          <PhPackage class="size-5" />
        </span>
        <Badge variant="secondary">{{ t("workshopPlaceholder.badge") }}</Badge>
        <p class="max-w-sm text-sm text-muted-foreground">{{ t("workshopPlaceholder.desc") }}</p>
      </div>
    </SectionCard>
  </PageShell>
</template>
