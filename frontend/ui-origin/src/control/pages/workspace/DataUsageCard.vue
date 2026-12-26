<script setup lang="ts">
// 工作区数据卡片：展示单个作品的占用、启动阶段与清理入口。

import { useI18n } from "vue-i18n";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import { formatBytes, formatTime } from "@src/ui/format";
import { phaseText } from "@src/ui/phase";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

defineProps<{
  usage: PluginUsageView;
  title: string;
  quotaBytes: number;
  isWeblet: boolean;
  busy?: boolean;
}>();

const emit = defineEmits<{
  "reset-data": [];
  "clear-site-data": [];
}>();

const { t } = useI18n();
</script>

<template>
  <Card class="gap-0 py-4">
    <CardContent class="flex flex-col gap-3 px-4">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div class="min-w-0">
          <p class="truncate text-sm font-medium text-foreground">{{ title }}</p>
          <p class="truncate text-xs text-muted-foreground">{{ usage.plugin_id }}</p>
        </div>
        <Badge variant="secondary">{{
          t("workspaceData.quota", { size: formatBytes(quotaBytes) })
        }}</Badge>
      </div>
      <div class="grid grid-cols-1 gap-1 text-xs text-muted-foreground sm:grid-cols-2">
        <span>{{ t("workspaceData.codeBytes", { size: formatBytes(usage.code_bytes) }) }}</span>
        <span>{{ t("workspaceData.dataBytes", { size: formatBytes(usage.data_bytes) }) }}</span>
        <span>{{ t("workspaceData.lastWrite", { time: formatTime(usage.last_write_at) }) }}</span>
        <span>
          {{
            t("workspaceData.memoryLabel", {
              value:
                usage.memory_bytes === null
                  ? t("workspaceData.memoryUnavailable")
                  : formatBytes(usage.memory_bytes),
            })
          }}
        </span>
      </div>
      <div v-if="usage.startup_phases.length > 0" class="flex flex-wrap items-center gap-1.5">
        <span class="text-xs text-muted-foreground">{{ t("workspaceData.recentStartup") }}</span>
        <Badge v-for="phase in usage.startup_phases" :key="phase.phase" variant="outline">
          {{ phaseText(phase.phase, t) }} {{ phase.elapsed_ms }} ms
        </Badge>
      </div>
      <p v-else class="text-xs text-muted-foreground">{{ t("workspaceData.noStartup") }}</p>
      <div class="flex flex-wrap items-center gap-2">
        <Button variant="destructive" size="sm" :disabled="busy" @click="emit('reset-data')">
          {{ t("workspaceData.resetData") }}
        </Button>
        <Button
          v-if="isWeblet"
          variant="destructive"
          size="sm"
          :disabled="busy"
          @click="emit('clear-site-data')"
        >
          {{ t("workspaceData.clearSiteData") }}
        </Button>
      </div>
    </CardContent>
  </Card>
</template>
