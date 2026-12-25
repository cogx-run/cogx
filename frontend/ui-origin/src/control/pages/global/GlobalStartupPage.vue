<script setup lang="ts">
// 全局管理 → 启动偏好。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { StartupMode } from "@cogx/shared/types/StartupMode";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const startupMode = ref<StartupMode>("restore_last_workspace");
const batchEnabled = ref(true);
const notice = ref<string | null>(null);
const loading = ref(true);

async function save(): Promise<void> {
  try {
    const result = await api.settings.set({
      startup_mode: startupMode.value,
      batch_startup_enabled: batchEnabled.value,
    });
    startupMode.value = result.settings.startup_mode;
    batchEnabled.value = result.settings.batch_startup_enabled;
    notice.value = t("globalStartup.saved");
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function load(): Promise<void> {
  try {
    const result = await api.settings.get();
    startupMode.value = result.settings.startup_mode;
    batchEnabled.value = result.settings.batch_startup_enabled;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

useActivePage({ domain: "global", menu: "startup", refresh: load });
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("globalStartup.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("globalStartup.desc") }}</p>
    <p v-if="notice !== null" class="text-xs text-sky-600">{{ notice }}</p>
    <div class="flex flex-col gap-2" :class="loading ? 'opacity-60' : ''">
      <label class="flex items-start gap-2 text-xs text-slate-800">
        <input v-model="startupMode" type="radio" value="restore_last_workspace" @change="save" />
        <span class="flex flex-col gap-0.5">
          <span class="font-medium">{{ t("globalStartup.restoreTitle") }}</span>
          <span class="text-[11px] text-slate-500">{{ t("globalStartup.restoreDesc") }}</span>
        </span>
      </label>
      <label class="flex items-start gap-2 text-xs text-slate-800">
        <input v-model="startupMode" type="radio" value="open_control_center" @change="save" />
        <span class="flex flex-col gap-0.5">
          <span class="font-medium">{{ t("globalStartup.controlTitle") }}</span>
          <span class="text-[11px] text-slate-500">{{ t("globalStartup.controlDesc") }}</span>
        </span>
      </label>
      <label class="flex items-start gap-2 text-xs text-slate-800">
        <input v-model="batchEnabled" type="checkbox" @change="save" />
        <span class="flex flex-col gap-0.5">
          <span class="font-medium">{{ t("globalStartup.batchTitle") }}</span>
          <span class="text-[11px] text-slate-500">{{ t("globalStartup.batchDesc") }}</span>
        </span>
      </label>
    </div>
  </section>
</template>
