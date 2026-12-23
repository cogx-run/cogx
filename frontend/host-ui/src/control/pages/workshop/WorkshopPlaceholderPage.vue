<script setup lang="ts">
// CogX 工坊占位页：未开放功能统一标记实现中。

import { useI18n } from "vue-i18n";

const { t } = useI18n();
defineProps<{ title: string }>();
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-6 shadow-sm">
    <div class="flex items-center gap-2">
      <h2 class="text-sm font-semibold text-slate-900">{{ title }}</h2>
      <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-500">
        {{ t("workshopPlaceholder.badge") }}
      </span>
    </div>
    <p class="text-xs text-slate-500">{{ t("workshopPlaceholder.desc") }}</p>
  </section>
</template>
