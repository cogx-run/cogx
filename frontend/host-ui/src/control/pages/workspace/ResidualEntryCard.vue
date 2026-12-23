<script setup lang="ts">
// 工作区残留数据卡片：展示残留标记与按类别清理入口。

import { useI18n } from "vue-i18n";
import type { ResidualEntryView } from "@cogx/shared/types/ResidualEntryView";
import { formatBytes } from "@src/ui/format";

defineProps<{
  entry: ResidualEntryView;
  isWeblet: boolean;
}>();

const emit = defineEmits<{
  "reset-config": [];
  "delete-storage": [];
  "clear-auth": [];
  "clear-site-data": [];
}>();

const { t } = useI18n();
</script>

<template>
  <div class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex flex-wrap items-center gap-1.5">
        <span class="text-xs font-medium text-slate-900">{{ entry.plugin_id }}</span>
        <span
          v-if="!entry.has_code"
          class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
        >
          {{ t("workspaceData.tagPendingInstall") }}
        </span>
        <span
          v-if="entry.has_storage"
          class="rounded bg-sky-100 px-1.5 py-0.5 text-[10px] text-sky-700"
        >
          {{ t("workspaceData.tagData") }}
        </span>
        <span
          v-if="entry.has_auth"
          class="rounded bg-purple-100 px-1.5 py-0.5 text-[10px] text-purple-700"
        >
          {{ t("workspaceData.tagAuth") }}
        </span>
        <span
          v-if="entry.has_config"
          class="rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] text-emerald-700"
        >
          {{ t("workspaceData.tagConfig") }}
        </span>
        <span
          v-if="entry.has_backups"
          class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600"
        >
          {{ t("workspaceData.tagBackups") }}
        </span>
      </div>
      <span class="text-[11px] text-slate-500">{{
        t("workspaceData.residualTotal", { size: formatBytes(entry.size_bytes) })
      }}</span>
    </div>
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        v-if="entry.has_config"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="emit('reset-config')"
      >
        {{ t("workspaceData.resetConfig") }}
      </button>
      <button
        v-if="entry.has_storage"
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="emit('delete-storage')"
      >
        {{ t("workspaceData.deleteData") }}
      </button>
      <button
        v-if="entry.has_auth"
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="emit('clear-auth')"
      >
        {{ t("workspaceData.clearAuth") }}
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
