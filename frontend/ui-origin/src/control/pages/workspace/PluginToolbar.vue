<script setup lang="ts">
// 插件管理工具栏：搜索、来源筛选、启用状态筛选与数量统计。

import { useI18n } from "vue-i18n";
import type { EnabledFilter } from "@src/ui/plugin-model";
import { Input } from "@src/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";

defineProps<{
  searchText: string;
  sourceFilter: string;
  enabledFilter: EnabledFilter;
  sources: Array<{ value: string; label: string }>;
  shown: number;
  total: number;
  disabled?: boolean;
}>();

const emit = defineEmits<{
  search: [value: string];
  source: [value: string];
  enabled: [value: EnabledFilter];
}>();

const { t } = useI18n();
</script>

<template>
  <div class="cogx-plugin-toolbar flex flex-wrap items-center gap-2">
    <Input
      class="w-64"
      :placeholder="t('workspacePlugins.searchPlaceholder')"
      :model-value="searchText"
      @update:model-value="emit('search', String($event))"
    />
    <Select
      :model-value="sourceFilter"
      :disabled="disabled === true"
      @update:model-value="(value) => emit('source', String(value))"
    >
      <SelectTrigger class="w-48">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value="all">{{ t("workspacePlugins.allSources") }}</SelectItem>
        <SelectItem v-for="source in sources" :key="source.value" :value="source.value">
          {{ source.label }}
        </SelectItem>
      </SelectContent>
    </Select>
    <Select
      :model-value="enabledFilter"
      :disabled="disabled === true"
      @update:model-value="(value) => emit('enabled', String(value) as EnabledFilter)"
    >
      <SelectTrigger class="w-36">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value="all">{{ t("workspacePlugins.allStates") }}</SelectItem>
        <SelectItem value="enabled">{{ t("workspacePlugins.enabled") }}</SelectItem>
        <SelectItem value="disabled">{{ t("workspacePlugins.disabled") }}</SelectItem>
      </SelectContent>
    </Select>
    <span class="cogx-plugin-toolbar__count text-xs text-muted-foreground">
      {{ t("workspacePlugins.count", { shown, total }) }}
    </span>
  </div>
</template>
