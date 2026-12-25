<script setup lang="ts">
// 全局管理 → 退出偏好：常驻托盘或关掉最后一个窗口后彻底退出。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExitMode } from "@cogx/shared/types/ExitMode";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";
import { Label } from "@src/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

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
  <PageShell :title="t('globalExit.title')" :description="t('globalExit.desc')">
    <SectionCard>
      <p v-if="notice !== null" class="text-sm text-muted-foreground">{{ notice }}</p>
      <RadioGroup
        v-model="exitMode"
        class="flex flex-col gap-2"
        :class="loading ? 'opacity-60' : ''"
        @update:model-value="save()"
      >
        <div class="flex items-start gap-3 rounded-lg border border-border p-4">
          <RadioGroupItem id="cogx-exit-tray" value="keep_in_tray" class="mt-0.5" />
          <div class="flex flex-col gap-1">
            <Label for="cogx-exit-tray" class="cursor-pointer text-sm font-medium">
              {{ t("globalExit.trayTitle") }}
            </Label>
            <p class="text-xs text-muted-foreground">{{ t("globalExit.trayDesc") }}</p>
          </div>
        </div>
        <div class="flex items-start gap-3 rounded-lg border border-border p-4">
          <RadioGroupItem id="cogx-exit-quit" value="quit_on_last_window" class="mt-0.5" />
          <div class="flex flex-col gap-1">
            <Label for="cogx-exit-quit" class="cursor-pointer text-sm font-medium">
              {{ t("globalExit.quitTitle") }}
            </Label>
            <p class="text-xs text-muted-foreground">{{ t("globalExit.quitDesc") }}</p>
          </div>
        </div>
      </RadioGroup>
    </SectionCard>
  </PageShell>
</template>
