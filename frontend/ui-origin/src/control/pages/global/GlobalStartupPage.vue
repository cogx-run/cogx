<script setup lang="ts">
// 全局管理 → 启动偏好：随 CogX 启动条目、启动控制中心开关与随系统登录自启。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { StartupEntry } from "@cogx/shared/types/StartupEntry";
import type { StartupPreferences } from "@cogx/shared/types/StartupPreferences";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";
import StartupEntryRow from "@src/control/pages/global/StartupEntryRow.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;
const notice = useToastNotice();
const pending = ref(false);
const autostart = ref(false);
const togglingAutostart = ref(false);

const startup = computed<StartupPreferences>(
  () => store.settings.value?.startup ?? { open_control_center: true, entries: [] },
);
const loading = computed(() => store.settings.value === null);

// 保存完整启动偏好；同一时间只允许一个请求。
async function saveStartup(next: StartupPreferences): Promise<void> {
  if (pending.value) {
    return;
  }
  pending.value = true;
  try {
    const result = await api.settings.update({ startup: next });
    store.settings.value = result.settings;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    pending.value = false;
  }
}

function setOpenControl(next: boolean): void {
  void saveStartup({ ...startup.value, open_control_center: next });
}

function addEntry(): void {
  if (workspaces.value.length === 0) {
    notice.value = t("globalStartup.noWorkspace");
    return;
  }
  const firstWorkspace = workspaces.value[0];
  if (firstWorkspace === undefined) {
    return;
  }
  const entry: StartupEntry = {
    enabled: true,
    workspace_id: firstWorkspace.workspace_id,
    target: null,
  };
  void saveStartup({ ...startup.value, entries: [...startup.value.entries, entry] });
}

function updateEntry(index: number, next: StartupEntry): void {
  const entries = startup.value.entries.map((item, itemIndex) =>
    itemIndex === index ? next : item,
  );
  void saveStartup({ ...startup.value, entries });
}

function removeEntry(index: number): void {
  const entries = startup.value.entries.filter((_, itemIndex) => itemIndex !== index);
  void saveStartup({ ...startup.value, entries });
}

async function loadAutostart(): Promise<void> {
  try {
    const result = await api.system.autostart.get();
    autostart.value = result.enabled;
  } catch (error) {
    notice.value = errorMessage(error);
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
    notice.value = result.enabled
      ? t("globalStartup.autostartOnNotice")
      : t("globalStartup.autostartOffNotice");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    togglingAutostart.value = false;
  }
}

onMounted(() => {
  void loadAutostart();
});
</script>

<template>
  <PageShell
    block="cogx-page-global-startup"
    :title="t('globalStartup.title')"
    :description="t('globalStartup.desc')"
  >
    <SettingRow
      :title="t('globalStartup.autostartLabel')"
      :description="t('globalStartup.autostartDesc')"
    >
      <Checkbox
        id="cogx-global-autostart"
        :model-value="autostart"
        :disabled="loading || togglingAutostart"
        @update:model-value="toggleAutostart($event === true)"
      />
    </SettingRow>

    <SectionCard
      block="cogx-page-global-startup__control-card"
      :title="t('globalStartup.controlSectionTitle')"
    >
      <div class="cogx-page-global-startup__control-row flex items-center gap-2">
        <Checkbox
          id="cogx-startup-open-control"
          :model-value="startup.open_control_center"
          :disabled="loading || pending"
          @update:model-value="setOpenControl($event === true)"
        />
        <Label for="cogx-startup-open-control" class="cursor-pointer text-sm font-normal">
          {{ t("globalStartup.startupControlLabel") }}
        </Label>
      </div>
      <p class="cogx-page-global-startup__control-desc text-xs text-muted-foreground">
        {{ t("globalStartup.startupControlDesc") }}
      </p>
    </SectionCard>

    <SectionCard
      block="cogx-page-global-startup__entries-card"
      :title="t('globalStartup.entriesTitle')"
      :description="t('globalStartup.entriesDesc')"
    >
      <template #actions>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-page-global-startup__add-button"
          :disabled="loading || pending || workspaces.length === 0"
          @click="addEntry"
        >
          {{ t("globalStartup.addEntry") }}
        </Button>
      </template>
      <p
        v-if="startup.entries.length === 0"
        class="cogx-page-global-startup__empty text-xs text-muted-foreground"
      >
        {{ t("globalStartup.entryEmpty") }}
      </p>
      <div v-else class="cogx-page-global-startup__entry-list flex flex-col gap-3">
        <StartupEntryRow
          v-for="(entry, index) in startup.entries"
          :key="index"
          :entry="entry"
          :workspaces="workspaces"
          :disabled="loading || pending"
          @update="updateEntry(index, $event)"
          @remove="removeEntry(index)"
        />
      </div>
    </SectionCard>
  </PageShell>
</template>
