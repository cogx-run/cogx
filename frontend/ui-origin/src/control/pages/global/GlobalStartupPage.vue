<script setup lang="ts">
// 全局管理 → 启动偏好：选择启动时恢复上次工作区还是直接打开控制中心。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { StartupMode } from "@cogx/shared/types/StartupMode";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { errorMessage } from "@cogx/ui-api";
import { Item } from "@src/components/ui/item";
import { Label } from "@src/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import PageShell from "@src/components/common/PageShell.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const startupMode = computed<StartupMode>(
  () => store.settings.value?.startup_mode ?? "restore_last_workspace",
);
const loading = computed(() => store.settings.value === null);
const notice = useToastNotice();
const pending = ref(false);

// 保存启动偏好；同一时间只允许一个请求。
async function save(next: StartupMode): Promise<void> {
  if (pending.value) {
    return;
  }
  pending.value = true;
  try {
    const result = await api.settings.update({ startup_mode: next });
    store.settings.value = result.settings;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    pending.value = false;
  }
}
</script>

<template>
  <PageShell
    block="cogx-page-global-startup"
    :title="t('globalStartup.title')"
    :description="t('globalStartup.desc')"
  >
    <div class="cogx-page-global-startup__mode-list">
      <RadioGroup
        :model-value="startupMode"
        class="flex flex-col gap-2"
        :disabled="loading || pending"
        @update:model-value="(value) => save(value as StartupMode)"
      >
        <Item
          bem="cogx-page-global-startup__mode-item cogx-page-global-startup__mode-item--restore"
          variant="outline"
          class="items-start bg-card"
        >
          <RadioGroupItem id="cogx-startup-restore" value="restore_last_workspace" class="mt-0.5" />
          <div class="cogx-page-global-startup__mode-content flex flex-col gap-1">
            <Label for="cogx-startup-restore" class="cursor-pointer text-sm font-medium">
              {{ t("globalStartup.restoreTitle") }}
            </Label>
            <p class="cogx-page-global-startup__mode-description text-xs text-muted-foreground">
              {{ t("globalStartup.restoreDesc") }}
            </p>
          </div>
        </Item>
        <Item
          bem="cogx-page-global-startup__mode-item cogx-page-global-startup__mode-item--control"
          variant="outline"
          class="items-start bg-card"
        >
          <RadioGroupItem id="cogx-startup-control" value="open_control_center" class="mt-0.5" />
          <div class="cogx-page-global-startup__mode-content flex flex-col gap-1">
            <Label for="cogx-startup-control" class="cursor-pointer text-sm font-medium">
              {{ t("globalStartup.controlTitle") }}
            </Label>
            <p class="cogx-page-global-startup__mode-description text-xs text-muted-foreground">
              {{ t("globalStartup.controlDesc") }}
            </p>
          </div>
        </Item>
      </RadioGroup>
    </div>
  </PageShell>
</template>
