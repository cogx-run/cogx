<script setup lang="ts">
// 分屏预设列表项：展示运行状态与槽位摘要，编辑/打开/删除通过 emit 交给页面执行。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import {
  layoutLabel,
  presetLayoutOptions,
  slotSummary,
} from "@src/control/pages/workspace/presets-helpers";

defineProps<{
  preset: PresetView;
  plugins: PluginViewModel[];
}>();

const emit = defineEmits<{
  edit: [];
  open: [];
  delete: [];
}>();

const { t } = useI18n();
const layoutOptions = computed(() => presetLayoutOptions(t));
</script>

<template>
  <div class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="min-w-0">
        <p class="truncate text-xs font-medium text-slate-900">{{ preset.name }}</p>
        <p class="truncate text-[11px] text-slate-500">
          {{ preset.preset_id }} ·
          {{
            preset.mode === "dock"
              ? t("workspacePresets.modeEmbedded")
              : t("workspacePresets.modeWindow")
          }}
          · {{ layoutLabel(preset.layout, layoutOptions) }}
        </p>
      </div>
      <div class="flex shrink-0 items-center gap-1">
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="
            preset.running ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
          "
        >
          {{
            preset.running
              ? preset.running_place === "window"
                ? t("workspacePresets.runningWindow")
                : t("workspacePresets.runningMain")
              : t("workspacePresets.notOpen")
          }}
        </span>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="emit('edit')"
        >
          {{ t("workspacePresets.edit") }}
        </button>
        <button
          type="button"
          class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
          @click="emit('open')"
        >
          {{ t("workspacePresets.open") }}
        </button>
        <button
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
          @click="emit('delete')"
        >
          {{ t("workspacePresets.delete") }}
        </button>
      </div>
    </div>
    <p class="text-[11px] text-slate-600">{{ slotSummary(preset, plugins, t) }}</p>
  </div>
</template>
