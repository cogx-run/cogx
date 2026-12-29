<script setup lang="ts">
// 全局管理 → 退出偏好：常驻托盘或关掉最后一个窗口后彻底退出。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExitMode } from "@cogx/shared/types/ExitMode";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { errorMessage } from "@cogx/ui-api";
import { Item } from "@src/components/ui/item";
import { Label } from "@src/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const exitMode = computed<ExitMode>(() => store.settings.value?.exit_mode ?? "keep_in_tray");
const loading = computed(() => store.settings.value === null);
const notice = useToastNotice();
const busy = ref(false);

async function save(next: ExitMode): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    const result = await api.settings.update({ exit_mode: next });
    store.settings.value = result.settings;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <PageShell
    block="cogx-page-global-exit"
    :title="t('globalExit.title')"
    :description="t('globalExit.desc')"
  >
    <SectionCard block="cogx-page-global-exit__mode-card">
      <div class="cogx-page-global-exit__mode-list">
        <RadioGroup
          :model-value="exitMode"
          class="flex flex-col gap-2"
          :class="loading ? 'opacity-60' : ''"
          :disabled="loading || busy"
          @update:model-value="(value) => save(value as ExitMode)"
        >
          <Item
            bem="cogx-page-global-exit__mode-item cogx-page-global-exit__mode-item--tray"
            variant="outline"
            class="items-start"
          >
            <RadioGroupItem id="cogx-exit-tray" value="keep_in_tray" class="mt-0.5" />
            <div class="cogx-page-global-exit__mode-content flex flex-col gap-1">
              <Label for="cogx-exit-tray" class="cursor-pointer text-sm font-medium">
                {{ t("globalExit.trayTitle") }}
              </Label>
              <p class="cogx-page-global-exit__mode-description text-xs text-muted-foreground">
                {{ t("globalExit.trayDesc") }}
              </p>
            </div>
          </Item>
          <Item
            bem="cogx-page-global-exit__mode-item cogx-page-global-exit__mode-item--quit"
            variant="outline"
            class="items-start"
          >
            <RadioGroupItem id="cogx-exit-quit" value="quit_on_last_window" class="mt-0.5" />
            <div class="cogx-page-global-exit__mode-content flex flex-col gap-1">
              <Label for="cogx-exit-quit" class="cursor-pointer text-sm font-medium">
                {{ t("globalExit.quitTitle") }}
              </Label>
              <p class="cogx-page-global-exit__mode-description text-xs text-muted-foreground">
                {{ t("globalExit.quitDesc") }}
              </p>
            </div>
          </Item>
        </RadioGroup>
      </div>
    </SectionCard>
  </PageShell>
</template>
