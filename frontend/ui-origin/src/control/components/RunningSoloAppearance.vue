<script setup lang="ts">
// 运行中插件页的 Solo/Weblet 外观设置块：置顶、穿透、边框、开发者工具、透明度与背景色。

import { useI18n } from "vue-i18n";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import { backgroundText, opacityPercent } from "@src/control/pages/workspace/running-format";

const { t } = useI18n();
defineProps<{
  soloWindow: SoloWindowState;
  isWeblet: boolean;
  devtoolsOpen: boolean;
}>();
const emit = defineEmits<{
  (event: "always-on-top", checked: boolean): void;
  (event: "click-through", checked: boolean): void;
  (event: "frame", checked: boolean): void;
  (event: "devtools", checked: boolean): void;
  (event: "opacity", percent: number): void;
  (event: "background-color", color: string): void;
  (event: "clear-background"): void;
}>();
</script>

<template>
  <div class="flex flex-col gap-2 rounded border border-slate-200 bg-white p-2.5">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-1.5 text-[11px] text-slate-600">
      <label class="flex items-center gap-1.5">
        <input
          type="checkbox"
          :checked="soloWindow.always_on_top"
          @change="emit('always-on-top', ($event.target as HTMLInputElement).checked)"
        />
        {{ t("workspaceRunning.alwaysOnTop") }}
      </label>
      <label class="flex items-center gap-1.5">
        <input
          type="checkbox"
          :checked="soloWindow.click_through"
          @change="emit('click-through', ($event.target as HTMLInputElement).checked)"
        />
        {{ t("workspaceRunning.clickThrough") }}
      </label>
      <label v-if="!isWeblet" class="flex items-center gap-1.5">
        <input
          type="checkbox"
          :checked="soloWindow.frame"
          @change="emit('frame', ($event.target as HTMLInputElement).checked)"
        />
        {{ t("workspaceRunning.systemFrame") }}
      </label>
      <span v-else class="text-slate-500">{{ t("workspaceRunning.webletFrame") }}</span>
      <label class="flex items-center gap-1.5">
        <input
          type="checkbox"
          :checked="devtoolsOpen"
          @change="emit('devtools', ($event.target as HTMLInputElement).checked)"
        />
        {{ t("workspaceRunning.devtools") }}
      </label>
    </div>
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
      <label class="flex flex-1 items-center gap-2 text-[11px] text-slate-600">
        <span class="shrink-0">{{ t("workspaceRunning.opacity") }}</span>
        <input
          type="range"
          min="10"
          max="100"
          step="1"
          class="min-w-32 flex-1"
          :value="opacityPercent(soloWindow)"
          @input="emit('opacity', Number(($event.target as HTMLInputElement).value))"
        />
        <span class="w-10 shrink-0 text-right tabular-nums">{{ opacityPercent(soloWindow) }}%</span>
      </label>
      <div class="flex items-center gap-2 text-[11px] text-slate-600">
        <span>{{ t("workspaceRunning.backgroundColor") }}</span>
        <input
          type="color"
          class="h-6 w-8 cursor-pointer rounded border border-slate-300 bg-white p-0.5"
          :value="soloWindow.background_color ?? '#ffffff'"
          @input="emit('background-color', ($event.target as HTMLInputElement).value.toUpperCase())"
        />
        <span class="w-20 font-mono text-[10px] text-slate-500">{{
          backgroundText(soloWindow, t)
        }}</span>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-600 hover:border-sky-500 disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="soloWindow.background_color === null"
          @click="emit('clear-background')"
        >
          {{ t("workspaceRunning.defaultBackground") }}
        </button>
      </div>
    </div>
  </div>
</template>
