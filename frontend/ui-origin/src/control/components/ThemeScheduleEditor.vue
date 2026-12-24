<script setup lang="ts">
// 主题定时切换编辑器：纯前端按时间段调用主题切换接口。

import { onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import {
  loadThemeSchedule,
  saveThemeSchedule,
  startThemeScheduler,
} from "@src/control/theme-schedule";
import type { ThemeScheduleRule } from "@src/control/theme-schedule";

const props = defineProps<{
  scope: string;
  themes: ThemeView[];
  applyTheme: (theme: string) => Promise<void>;
}>();

const { t } = useI18n();
const enabled = ref(false);
const rules = ref<ThemeScheduleRule[]>([]);
const notice = ref<string | null>(null);
let stopScheduler: (() => void) | null = null;

function startScheduler(): void {
  if (stopScheduler !== null) {
    stopScheduler();
    stopScheduler = null;
  }
  stopScheduler = startThemeScheduler(props.scope, props.applyTheme);
}

function addRule(): void {
  rules.value.push({ start: "08:00", end: "18:00", theme: "" });
}

function removeRule(index: number): void {
  rules.value.splice(index, 1);
}

function save(): void {
  saveThemeSchedule(props.scope, { enabled: enabled.value, rules: rules.value });
  startScheduler();
  notice.value = t("appearance.scheduleSaved");
}

onMounted(() => {
  const config = loadThemeSchedule(props.scope);
  enabled.value = config.enabled;
  rules.value = config.rules.map((rule) => ({ ...rule }));
  startScheduler();
});

onUnmounted(() => {
  if (stopScheduler !== null) {
    stopScheduler();
    stopScheduler = null;
  }
});
</script>

<template>
  <div class="flex flex-col gap-2 rounded border border-slate-200 p-3">
    <h3 class="text-xs font-semibold text-slate-700">{{ t("appearance.scheduleTitle") }}</h3>
    <label class="flex items-center gap-2 text-xs text-slate-800">
      <input v-model="enabled" type="checkbox" />
      <span>{{ t("appearance.scheduleEnable") }}</span>
    </label>
    <div
      v-for="(rule, index) in rules"
      :key="index"
      class="flex flex-wrap items-center gap-2 text-xs"
    >
      <input
        v-model="rule.start"
        type="time"
        class="rounded border border-slate-300 px-1 py-0.5"
        :aria-label="t('appearance.scheduleStart')"
      />
      <span class="text-slate-400">-</span>
      <input
        v-model="rule.end"
        type="time"
        class="rounded border border-slate-300 px-1 py-0.5"
        :aria-label="t('appearance.scheduleEnd')"
      />
      <select
        v-model="rule.theme"
        class="min-w-0 flex-1 rounded border border-slate-300 px-1 py-0.5"
      >
        <option value="">{{ t("appearance.noTheme") }}</option>
        <option v-for="theme in themes" :key="theme.theme_id" :value="theme.theme_id">
          {{ theme.title }}
        </option>
      </select>
      <button
        type="button"
        class="rounded border border-rose-300 px-2 py-0.5 text-[11px] text-rose-600"
        @click="removeRule(index)"
      >
        {{ t("appearance.scheduleRemove") }}
      </button>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <button
        type="button"
        class="rounded border border-slate-300 px-2 py-0.5 text-[11px] text-slate-700"
        @click="addRule"
      >
        {{ t("appearance.scheduleAdd") }}
      </button>
      <button
        type="button"
        class="rounded bg-sky-600 px-2 py-0.5 text-[11px] text-white"
        @click="save"
      >
        {{ t("appearance.scheduleSave") }}
      </button>
      <span v-if="notice !== null" class="text-[11px] text-sky-600">{{ notice }}</span>
    </div>
  </div>
</template>
