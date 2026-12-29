<script setup lang="ts">
// 全局管理 → 系统接入：网络代理、开机自启与开发者模式。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import { Switch } from "@src/components/ui/switch";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const proxy = ref("");
const syncedProxy = ref<string | null>(null);
const loading = ref(true);
const savingProxy = ref(false);
const togglingAutostart = ref(false);
const togglingDeveloper = ref(false);
const notice = useToastNotice();
const autostart = ref(false);
const developerMode = computed(() => store.settings.value?.developer_mode ?? false);

watch(
  store.settings,
  (next) => {
    if (next === null) {
      return;
    }
    const value = next.network_proxy ?? "";
    if (syncedProxy.value !== value) {
      syncedProxy.value = value;
      proxy.value = value;
    }
  },
  { immediate: true },
);

async function load(): Promise<void> {
  loading.value = true;
  try {
    const settingsPromise =
      store.settings.value === null ? store.refreshSettings() : Promise.resolve();
    const [autostartResult] = await Promise.all([api.system.autostart.get(), settingsPromise]);
    autostart.value = autostartResult.enabled;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function saveProxy(): Promise<void> {
  if (savingProxy.value) {
    return;
  }
  savingProxy.value = true;
  notice.value = null;
  try {
    const trimmed = proxy.value.trim();
    const result = await api.settings.update({
      network_proxy: trimmed.length > 0 ? trimmed : null,
    });
    const saved = result.settings;
    store.settings.value = saved;
    proxy.value = saved.network_proxy ?? "";
    syncedProxy.value = proxy.value;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    savingProxy.value = false;
  }
}

async function clearProxy(): Promise<void> {
  if (savingProxy.value) {
    return;
  }
  savingProxy.value = true;
  notice.value = null;
  try {
    const result = await api.settings.update({ network_proxy: null });
    store.settings.value = result.settings;
    proxy.value = "";
    syncedProxy.value = "";
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    savingProxy.value = false;
  }
}

async function toggleAutostart(next: boolean): Promise<void> {
  if (togglingAutostart.value) {
    return;
  }
  togglingAutostart.value = true;
  notice.value = null;
  try {
    const result = await api.system.autostart.set({ enabled: next });
    autostart.value = result.enabled;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    togglingAutostart.value = false;
  }
}

async function toggleDeveloperMode(next: boolean): Promise<void> {
  if (togglingDeveloper.value) {
    return;
  }
  togglingDeveloper.value = true;
  notice.value = null;
  try {
    const result = await api.settings.update({ developer_mode: next });
    store.settings.value = result.settings;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    togglingDeveloper.value = false;
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <PageShell
    block="cogx-page-global-system"
    :title="t('globalSystem.title')"
    :description="t('globalSystem.desc')"
  >
    <SectionCard
      block="cogx-page-global-system__proxy-card"
      :title="t('globalSystem.proxyTitle')"
      :description="t('globalSystem.proxyDesc')"
    >
      <div
        class="cogx-page-global-system__proxy-field flex flex-wrap items-center gap-2"
        :class="loading ? 'opacity-60' : ''"
      >
        <Input
          v-model="proxy"
          class="max-w-md flex-1"
          :placeholder="t('globalSystem.proxyPlaceholder')"
          @keyup.enter="saveProxy"
        />
        <Button
          bem="cogx-page-global-system__save-proxy-button"
          :loading="savingProxy"
          @click="saveProxy"
        >
          {{ t("globalSystem.saveProxy") }}
        </Button>
        <Button
          bem="cogx-page-global-system__clear-proxy-button"
          variant="outline"
          :loading="savingProxy"
          :disabled="proxy.trim().length === 0"
          @click="clearProxy"
        >
          {{ t("globalSystem.clearProxy") }}
        </Button>
      </div>
    </SectionCard>
    <div class="cogx-page-global-system__autostart-row">
      <SettingRow
        :title="t('globalSystem.autostartLabel')"
        :description="t('globalSystem.autostartDesc')"
      >
        <Switch
          :model-value="autostart"
          :disabled="loading || togglingAutostart"
          @update:model-value="toggleAutostart($event)"
        />
      </SettingRow>
    </div>
    <div class="cogx-page-global-system__developer-row">
      <SettingRow
        :title="t('globalSystem.developerModeLabel')"
        :description="t('globalSystem.developerModeDesc')"
      >
        <Switch
          :model-value="developerMode"
          :disabled="loading || togglingDeveloper"
          @update:model-value="toggleDeveloperMode($event)"
        />
      </SettingRow>
    </div>
  </PageShell>
</template>
