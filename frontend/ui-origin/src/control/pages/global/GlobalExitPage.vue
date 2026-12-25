<script setup lang="ts">
// 全局管理 → 退出偏好：常驻托盘或关掉最后一个窗口后彻底退出。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExitMode } from "@cogx/shared/types/ExitMode";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const exitMode = ref<ExitMode>("keep_in_tray");
const notice = ref<string | null>(null);
const loading = ref(true);

async function save(): Promise<void> {
  try {
    const result = await api.settings.set({ exit_mode: exitMode.value });
    exitMode.value = result.settings.exit_mode;
    notice.value = t("globalExit.saved");
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function load(): Promise<void> {
  try {
    const result = await api.settings.get();
    exitMode.value = result.settings.exit_mode;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

useActivePage({ domain: "global", menu: "exit", refresh: load });
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("globalExit.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("globalExit.desc") }}</p>
    <p v-if="notice !== null" class="text-xs text-sky-600">{{ notice }}</p>
    <div class="flex flex-col gap-2" :class="loading ? 'opacity-60' : ''">
      <label class="flex items-start gap-2 text-xs text-slate-800">
        <input v-model="exitMode" type="radio" value="keep_in_tray" @change="save" />
        <span class="flex flex-col gap-0.5">
          <span class="font-medium">{{ t("globalExit.trayTitle") }}</span>
          <span class="text-[11px] text-slate-500">{{ t("globalExit.trayDesc") }}</span>
        </span>
      </label>
      <label class="flex items-start gap-2 text-xs text-slate-800">
        <input v-model="exitMode" type="radio" value="quit_on_last_window" @change="save" />
        <span class="flex flex-col gap-0.5">
          <span class="font-medium">{{ t("globalExit.quitTitle") }}</span>
          <span class="text-[11px] text-slate-500">{{ t("globalExit.quitDesc") }}</span>
        </span>
      </label>
    </div>
  </section>
</template>
