<script setup lang="ts">
// 运行中插件卡片：展示运行形态、时长与状态，提供形态切换、窗口外观与关闭禁用入口。

import { useI18n } from "vue-i18n";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import RunningSoloAppearance from "@src/control/components/RunningSoloAppearance.vue";
import { formatDuration, modeText, stateText } from "@src/control/pages/workspace/running-format";
import { formatBytes } from "@src/ui/format";

defineProps<{
  plugin: RunningPluginView;
  now: number;
}>();

const emit = defineEmits<{
  "switch-mode": [];
  center: [];
  close: [];
  disable: [];
  "always-on-top": [checked: boolean];
  "click-through": [checked: boolean];
  frame: [checked: boolean];
  devtools: [open: boolean];
  opacity: [percent: number];
  "background-color": [color: string];
  "clear-background": [];
}>();

const { t } = useI18n();
</script>

<template>
  <div class="flex flex-col gap-2 rounded border border-slate-200 bg-slate-50/70 p-3">
    <div class="flex flex-wrap items-start justify-between gap-2">
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-1.5">
          <p class="truncate text-xs font-medium text-slate-900">{{ plugin.title }}</p>
          <span
            class="rounded px-1.5 py-0.5 text-[10px]"
            :class="
              plugin.mode === 'solo' ? 'bg-sky-100 text-sky-700' : 'bg-slate-200 text-slate-600'
            "
          >
            {{ modeText(plugin, t) }}
          </span>
          <span
            v-if="plugin.is_weblet"
            class="rounded bg-indigo-100 px-1.5 py-0.5 text-[10px] text-indigo-700"
          >
            Weblet
          </span>
          <span
            v-if="plugin.preset_id !== null"
            class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
          >
            {{ t("workspaceRunning.presetTag", { id: plugin.preset_id }) }}
          </span>
        </div>
        <p class="truncate text-[11px] text-slate-500">
          {{ plugin.plugin_id }} ·
          {{
            t("workspaceRunning.runningFor", {
              duration: formatDuration(plugin.started_at, now, t),
            })
          }}
          · {{ t("workspaceRunning.stateLabel", { state: stateText(plugin.state, t) }) }}
          <template v-if="plugin.memory_bytes !== null">
            ·
            {{ t("workspaceRunning.memoryEstimate", { size: formatBytes(plugin.memory_bytes) }) }}
          </template>
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-1.5">
        <button
          v-if="!plugin.is_weblet"
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="emit('switch-mode')"
        >
          {{
            plugin.mode === "solo"
              ? t("workspaceRunning.switchToDock")
              : t("workspaceRunning.switchToSolo")
          }}
        </button>
        <button
          v-if="plugin.mode === 'solo'"
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="emit('center')"
        >
          {{ t("workspaceRunning.center") }}
        </button>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="emit('close')"
        >
          {{ t("workspaceRunning.closePlugin") }}
        </button>
        <button
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
          @click="emit('disable')"
        >
          {{ t("workspaceRunning.disablePlugin") }}
        </button>
      </div>
    </div>

    <RunningSoloAppearance
      v-if="plugin.mode === 'solo' && plugin.solo_window !== null"
      :solo-window="plugin.solo_window"
      :is-weblet="plugin.is_weblet"
      :devtools-open="plugin.devtools_open"
      @always-on-top="emit('always-on-top', $event)"
      @click-through="emit('click-through', $event)"
      @frame="emit('frame', $event)"
      @devtools="emit('devtools', $event)"
      @opacity="emit('opacity', $event)"
      @background-color="emit('background-color', $event)"
      @clear-background="emit('clear-background')"
    />
    <p v-else-if="plugin.mode === 'dock'" class="text-[11px] text-slate-400">
      {{ t("workspaceRunning.dockHint") }}
    </p>
  </div>
</template>
