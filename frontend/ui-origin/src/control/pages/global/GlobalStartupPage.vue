<script setup lang="ts">
// 全局管理 → 启动偏好。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { StartupMode } from "@cogx/shared/types/StartupMode";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useActivePage } from "@src/control/composables/useActivePage";
import { errorMessage } from "@cogx/ui-api";
import { Item } from "@src/components/ui/item";
import { Label } from "@src/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import { Switch } from "@src/components/ui/switch";
import PageShell from "@src/components/common/PageShell.vue";
import SettingRow from "@src/components/common/SettingRow.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const startupMode = ref<StartupMode>("restore_last_workspace");
const batchEnabled = ref(true);
const notice = useToastNotice();
const loading = ref(true);
const pending = ref<"mode" | "batch" | null>(null);

// 保存启动偏好：按操作来源记录 pending，只禁用被操作的那一项，避免其他控件闪动。
async function save(
  key: "mode" | "batch",
  patch: { startup_mode?: StartupMode; batch_startup_enabled?: boolean },
): Promise<void> {
  if (pending.value !== null) {
    return;
  }
  pending.value = key;
  try {
    const result = await api.settings.set({
      startup_mode: patch.startup_mode ?? startupMode.value,
      batch_startup_enabled: patch.batch_startup_enabled ?? batchEnabled.value,
    });
    startupMode.value = result.settings.startup_mode;
    batchEnabled.value = result.settings.batch_startup_enabled;
    notice.value = t("globalStartup.saved");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    pending.value = null;
  }
}

async function load(): Promise<void> {
  loading.value = true;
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
  <PageShell :title="t('globalStartup.title')" :description="t('globalStartup.desc')">
    <div class="flex flex-col gap-3" :class="loading ? 'opacity-60' : ''">
      <RadioGroup
        :model-value="startupMode"
        class="flex flex-col gap-2"
        :disabled="loading || pending === 'mode'"
        @update:model-value="(value) => save('mode', { startup_mode: value as StartupMode })"
      >
        <Item variant="outline" class="items-start bg-card">
          <RadioGroupItem id="cogx-startup-restore" value="restore_last_workspace" class="mt-0.5" />
          <div class="flex flex-col gap-1">
            <Label for="cogx-startup-restore" class="cursor-pointer text-sm font-medium">
              {{ t("globalStartup.restoreTitle") }}
            </Label>
            <p class="text-xs text-muted-foreground">{{ t("globalStartup.restoreDesc") }}</p>
          </div>
        </Item>
        <Item variant="outline" class="items-start bg-card">
          <RadioGroupItem id="cogx-startup-control" value="open_control_center" class="mt-0.5" />
          <div class="flex flex-col gap-1">
            <Label for="cogx-startup-control" class="cursor-pointer text-sm font-medium">
              {{ t("globalStartup.controlTitle") }}
            </Label>
            <p class="text-xs text-muted-foreground">{{ t("globalStartup.controlDesc") }}</p>
          </div>
        </Item>
      </RadioGroup>
      <SettingRow
        :title="t('globalStartup.batchTitle')"
        :description="t('globalStartup.batchDesc')"
      >
        <Switch
          :model-value="batchEnabled"
          :disabled="loading || pending === 'batch'"
          @update:model-value="
            (checked) => save('batch', { batch_startup_enabled: checked === true })
          "
        />
      </SettingRow>
    </div>
  </PageShell>
</template>
