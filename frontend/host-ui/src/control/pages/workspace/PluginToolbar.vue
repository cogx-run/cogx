<script setup lang="ts">
// 插件管理工具栏：搜索、来源筛选、启用状态筛选与数量统计。

import { useI18n } from "vue-i18n";
import type { EnabledFilter } from "@src/control/pages/workspace/plugin-filter";

defineProps<{
  searchText: string;
  sourceFilter: string;
  enabledFilter: EnabledFilter;
  sources: string[];
  shown: number;
  total: number;
}>();

const emit = defineEmits<{
  search: [value: string];
  source: [value: string];
  enabled: [value: EnabledFilter];
}>();

const { t } = useI18n();
</script>

<template>
  <div class="flex flex-wrap items-center gap-2">
    <input
      class="w-64 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400"
      :placeholder="t('workspacePlugins.searchPlaceholder')"
      :value="searchText"
      @input="emit('search', ($event.target as HTMLInputElement).value)"
    />
    <select
      class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      :value="sourceFilter"
      @change="emit('source', ($event.target as HTMLSelectElement).value)"
    >
      <option value="all">{{ t("workspacePlugins.allSources") }}</option>
      <option v-for="source in sources" :key="source" :value="source">{{ source }}</option>
    </select>
    <select
      class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      :value="enabledFilter"
      @change="emit('enabled', ($event.target as HTMLSelectElement).value as EnabledFilter)"
    >
      <option value="all">{{ t("workspacePlugins.allStates") }}</option>
      <option value="enabled">{{ t("workspacePlugins.enabled") }}</option>
      <option value="disabled">{{ t("workspacePlugins.disabled") }}</option>
    </select>
    <span class="text-[11px] text-slate-500">
      {{
        t("workspacePlugins.count", {
          shown,
          total,
        })
      }}
    </span>
  </div>
</template>
