<script setup lang="ts">
// 工作区数据卡片：展示单个插件的占用、启动阶段与清理入口。

import { useI18n } from "vue-i18n";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import { formatBytes, formatTime } from "@src/ui/format";
import { phaseText } from "@src/ui/phase";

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
  <div class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="min-w-0">
        <p class="truncate text-xs font-medium text-slate-900">{{ title }}</p>
        <p class="truncate text-[10px] text-slate-500">{{ usage.plugin_id }}</p>
      </div>
      <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600">
        {{ t("workspaceData.quota", { size: formatBytes(quotaBytes) }) }}
      </span>
    </div>
    <div class="grid grid-cols-1 gap-1 text-[11px] text-slate-600 sm:grid-cols-2">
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
    <div v-if="usage.startup_phases.length > 0" class="flex flex-wrap items-center gap-1">
      <span class="text-[10px] text-slate-500">{{ t("workspaceData.recentStartup") }}</span>
      <span
        v-for="phase in usage.startup_phases"
        :key="phase.phase"
        class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-700"
      >
        {{ phaseText(phase.phase, t) }} {{ phase.elapsed_ms }} ms
      </span>
    </div>
    <p v-else class="text-[10px] text-slate-500">{{ t("workspaceData.noStartup") }}</p>
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="emit('reset-data')"
      >
        {{ t("workspaceData.resetData") }}
      </button>
      <button
        v-if="isWeblet"
        type="button"
        class="rounded border border-amber-300 bg-white px-2 py-1 text-xs text-amber-700 hover:bg-amber-50"
        @click="emit('clear-site-data')"
      >
        {{ t("workspaceData.clearSiteData") }}
      </button>
    </div>
  </div>
</template>
