<script setup lang="ts">
// 全局管理 → 系统接入：网络代理与开机自启。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const proxy = ref("");
const loading = ref(true);
const busy = ref(false);
const notice = ref<string | null>(null);
const autostart = ref(false);

async function load(): Promise<void> {
  loading.value = true;
  try {
    const [settingsResult, autostartResult] = await Promise.all([
      api.settings.get(),
      api.system.autostart.get(),
    ]);
    proxy.value = settingsResult.settings.network_proxy ?? "";
    autostart.value = autostartResult.enabled;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function saveProxy(): Promise<void> {
  busy.value = true;
  notice.value = null;
  try {
    const trimmed = proxy.value.trim();
    const result = await api.settings.set({
      network_proxy: trimmed.length > 0 ? trimmed : null,
    });
    const saved = result.settings;
    proxy.value = saved.network_proxy ?? "";
    notice.value = t(
      saved.network_proxy === null ? "globalSystem.proxyCleared" : "globalSystem.proxySaved",
    );
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

async function clearProxy(): Promise<void> {
  busy.value = true;
  notice.value = null;
  try {
    await api.settings.set({ network_proxy: null });
    proxy.value = "";
    notice.value = t("globalSystem.proxyCleared");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

async function toggleAutostart(next: boolean): Promise<void> {
  busy.value = true;
  notice.value = null;
  try {
    const result = await api.system.autostart.set({ enabled: next });
    autostart.value = result.enabled;
    notice.value = t(
      autostart.value ? "globalSystem.autostartOnNotice" : "globalSystem.autostartOffNotice",
    );
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

useActivePage({ domain: "global", menu: "system", refresh: load });
</script>

<template>
  <section class="flex flex-col gap-4 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div>
      <h2 class="text-sm font-semibold text-slate-900">{{ t("globalSystem.title") }}</h2>
      <p class="text-xs text-slate-500">{{ t("globalSystem.desc") }}</p>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-col gap-2" :class="loading ? 'opacity-60' : ''">
      <h3 class="text-xs font-semibold text-slate-900">{{ t("globalSystem.proxyTitle") }}</h3>
      <p class="text-[11px] text-slate-500">{{ t("globalSystem.proxyDesc") }}</p>
      <div class="flex flex-wrap items-center gap-2">
        <input
          v-model="proxy"
          class="w-80 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400"
          :placeholder="t('globalSystem.proxyPlaceholder')"
          @keyup.enter="saveProxy"
        />
        <button
          type="button"
          class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500 disabled:opacity-50"
          :disabled="busy"
          @click="saveProxy"
        >
          {{ t("globalSystem.saveProxy") }}
        </button>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:opacity-50"
          :disabled="busy || proxy.trim().length === 0"
          @click="clearProxy"
        >
          {{ t("globalSystem.clearProxy") }}
        </button>
      </div>
    </div>
    <div class="flex flex-col gap-2 border-t border-slate-200 pt-3">
      <h3 class="text-xs font-semibold text-slate-900">{{ t("globalSystem.autostartTitle") }}</h3>
      <label class="flex items-center gap-2 text-xs text-slate-700">
        <input
          type="checkbox"
          :checked="autostart"
          :disabled="busy || loading"
          @change="toggleAutostart(($event.target as HTMLInputElement).checked)"
        />
        {{ t("globalSystem.autostartLabel") }}
      </label>
      <p class="text-[11px] text-slate-500">{{ t("globalSystem.autostartDesc") }}</p>
    </div>
  </section>
</template>
