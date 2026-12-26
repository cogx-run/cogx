<script setup lang="ts">
// 全局管理 → 系统接入：网络代理、开机自启与开发者模式。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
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
const loading = ref(true);
const savingProxy = ref(false);
const togglingAutostart = ref(false);
const togglingDeveloper = ref(false);
const notice = useToastNotice();
const autostart = ref(false);
const developerMode = ref(false);

async function load(): Promise<void> {
  loading.value = true;
  try {
    const [settingsResult, autostartResult] = await Promise.all([
      api.settings.get(),
      api.system.autostart.get(),
    ]);
    proxy.value = settingsResult.settings.network_proxy ?? "";
    autostart.value = autostartResult.enabled;
    developerMode.value = settingsResult.settings.developer_mode;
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
    await api.settings.set({ network_proxy: null });
    proxy.value = "";
    notice.value = t("globalSystem.proxyCleared");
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
    notice.value = t(
      autostart.value ? "globalSystem.autostartOnNotice" : "globalSystem.autostartOffNotice",
    );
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
    const result = await api.settings.set({ developer_mode: next });
    developerMode.value = result.settings.developer_mode;
    notice.value = t(
      developerMode.value
        ? "globalSystem.developerModeOnNotice"
        : "globalSystem.developerModeOffNotice",
    );
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    togglingDeveloper.value = false;
  }
}

useActivePage({ domain: "global", menu: "system", refresh: load });
</script>

<template>
  <PageShell :title="t('globalSystem.title')" :description="t('globalSystem.desc')">
    <SectionCard :title="t('globalSystem.proxyTitle')" :description="t('globalSystem.proxyDesc')">
      <div class="flex flex-wrap items-center gap-2" :class="loading ? 'opacity-60' : ''">
        <Input
          v-model="proxy"
          class="max-w-md flex-1"
          :placeholder="t('globalSystem.proxyPlaceholder')"
          @keyup.enter="saveProxy"
        />
        <Button :loading="savingProxy" @click="saveProxy">
          {{ t("globalSystem.saveProxy") }}
        </Button>
        <Button
          variant="outline"
          :loading="savingProxy"
          :disabled="proxy.trim().length === 0"
          @click="clearProxy"
        >
          {{ t("globalSystem.clearProxy") }}
        </Button>
      </div>
    </SectionCard>
    <SettingRow
      :title="t('globalSystem.autostartTitle')"
      :description="t('globalSystem.autostartDesc')"
    >
      <span class="text-xs text-muted-foreground">{{ t("globalSystem.autostartLabel") }}</span>
      <Switch
        :model-value="autostart"
        :disabled="loading || togglingAutostart"
        @update:model-value="toggleAutostart($event)"
      />
    </SettingRow>
    <SettingRow
      :title="t('globalSystem.developerModeTitle')"
      :description="t('globalSystem.developerModeDesc')"
    >
      <span class="text-xs text-muted-foreground">{{ t("globalSystem.developerModeLabel") }}</span>
      <Switch
        :model-value="developerMode"
        :disabled="loading || togglingDeveloper"
        @update:model-value="toggleDeveloperMode($event)"
      />
    </SettingRow>
  </PageShell>
</template>
