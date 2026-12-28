<script setup lang="ts">
// 工作区数据卡片：展示单个插件的占用、启动阶段与清理入口。

import { useI18n } from "vue-i18n";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import { formatBytes, formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

defineProps<{
  usage: PluginUsageView;
  title: string;
  quotaBytes: number;
  isWeblet: boolean;
}>();

const emit = defineEmits<{
  "reset-data": [];
  "clear-site-data": [];
}>();

const { t } = useI18n();
</script>

<template>
  <Card bem="cogx-data-usage-card" class="gap-0 py-4">
    <CardContent class="flex flex-col gap-3 px-4">
      <div class="cogx-data-usage-card__header flex flex-wrap items-start justify-between gap-2">
        <div class="cogx-data-usage-card__main min-w-0">
          <p class="cogx-data-usage-card__title truncate text-sm font-medium text-foreground">
            {{ title }}
          </p>
          <p class="cogx-data-usage-card__meta truncate text-xs text-muted-foreground">
            {{ usage.plugin_id }}
          </p>
        </div>
        <Badge variant="secondary">{{
          t("workspaceData.quota", { size: formatBytes(quotaBytes) })
        }}</Badge>
      </div>
      <div
        class="cogx-data-usage-card__stats grid grid-cols-1 gap-1 text-xs text-muted-foreground sm:grid-cols-2"
      >
        <span class="cogx-data-usage-card__stat">{{
          t("workspaceData.codeBytes", { size: formatBytes(usage.code_bytes) })
        }}</span>
        <span class="cogx-data-usage-card__stat">{{
          t("workspaceData.dataBytes", { size: formatBytes(usage.data_bytes) })
        }}</span>
        <span class="cogx-data-usage-card__stat">{{
          t("workspaceData.lastWrite", { time: formatTime(usage.last_write_at) })
        }}</span>
      </div>
      <div class="cogx-data-usage-card__actions flex flex-wrap items-center gap-2">
        <Button
          variant="destructive"
          size="sm"
          bem="cogx-data-usage-card__reset-data-button"
          @click="emit('reset-data')"
        >
          {{ t("workspaceData.resetData") }}
        </Button>
        <Button
          v-if="isWeblet"
          variant="destructive"
          size="sm"
          bem="cogx-data-usage-card__clear-site-data-button"
          @click="emit('clear-site-data')"
        >
          {{ t("workspaceData.clearSiteData") }}
        </Button>
      </div>
    </CardContent>
  </Card>
</template>
