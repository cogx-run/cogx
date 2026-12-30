<script setup lang="ts">
// 全局管理 → 网络代理：手动输入 Rust 侧请求代理，支持读取系统代理、保存与清除。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const notice = useToastNotice();

const proxy = ref("");
const syncedProxy = ref<string | null>(null);
const loading = ref(true);
const savingProxy = ref(false);
const readingProxy = ref(false);

const currentProxy = computed(() => store.settings.value?.network_proxy ?? "");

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
    if (store.settings.value === null) {
      await store.refreshSettings();
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function readSystemProxy(): Promise<void> {
  if (readingProxy.value) {
    return;
  }
  readingProxy.value = true;
  notice.value = null;
  try {
    const result = await api.system.system_proxy.get();
    if (result.proxy === null || result.proxy.trim().length === 0) {
      notice.value = t("globalProxy.readEmpty");
      return;
    }
    proxy.value = result.proxy;
    notice.value = t("globalProxy.readFilled");
  } catch (error) {
    notice.value = t("globalProxy.readFailed", { message: errorMessage(error) });
  } finally {
    readingProxy.value = false;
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
    store.settings.value = result.settings;
    proxy.value = result.settings.network_proxy ?? "";
    syncedProxy.value = proxy.value;
    notice.value = t("globalProxy.saved");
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
    notice.value = t("globalProxy.cleared");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    savingProxy.value = false;
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <PageShell
    block="cogx-page-global-proxy"
    :title="t('globalProxy.title')"
    :description="t('globalProxy.desc')"
  >
    <SectionCard block="cogx-page-global-proxy__proxy-card">
      <div
        class="cogx-page-global-proxy__proxy-field flex flex-wrap items-center gap-2"
        :class="loading ? 'opacity-60' : ''"
      >
        <Input
          v-model="proxy"
          class="cogx-page-global-proxy__input max-w-md flex-1"
          :placeholder="t('globalProxy.placeholder')"
          :disabled="loading || savingProxy || readingProxy"
          @keyup.enter="saveProxy"
        />
        <Button
          variant="outline"
          bem="cogx-page-global-proxy__read-button"
          :loading="readingProxy"
          :disabled="loading || savingProxy"
          @click="readSystemProxy"
        >
          {{ t("globalProxy.readSystem") }}
        </Button>
        <Button
          bem="cogx-page-global-proxy__save-button"
          :loading="savingProxy"
          :disabled="loading || readingProxy"
          @click="saveProxy"
        >
          {{ t("globalProxy.save") }}
        </Button>
        <Button
          variant="outline"
          bem="cogx-page-global-proxy__clear-button"
          :loading="savingProxy"
          :disabled="loading || readingProxy || currentProxy.length === 0"
          @click="clearProxy"
        >
          {{ t("globalProxy.clear") }}
        </Button>
      </div>
      <p class="cogx-page-global-proxy__hint text-xs text-muted-foreground">
        {{ t("globalProxy.hint") }}
      </p>
    </SectionCard>
  </PageShell>
</template>
