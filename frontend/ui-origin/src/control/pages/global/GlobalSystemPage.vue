<script setup lang="ts">
// 全局管理 → 系统接入：开发者工具栏开关与文件关联、右键菜单、CLI、DeepLink 占位。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { errorMessage } from "@cogx/ui-api";
import { Badge } from "@src/components/ui/badge";
import { Checkbox } from "@src/components/ui/checkbox";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const notice = useToastNotice();
const loading = ref(true);
const togglingDeveloper = ref(false);
const developerMode = computed(() => store.settings.value?.developer_mode ?? false);

const comingSoonItems = computed(() => [
  {
    key: "fileAssociation",
    title: t("globalSystem.fileAssocTitle"),
    desc: t("globalSystem.fileAssocDesc"),
  },
  {
    key: "contextMenu",
    title: t("globalSystem.contextMenuTitle"),
    desc: t("globalSystem.contextMenuDesc"),
  },
  { key: "cli", title: t("globalSystem.cliTitle"), desc: t("globalSystem.cliDesc") },
  { key: "deeplink", title: t("globalSystem.deeplinkTitle"), desc: t("globalSystem.deeplinkDesc") },
]);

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

async function toggleDeveloperMode(next: boolean): Promise<void> {
  if (togglingDeveloper.value) {
    return;
  }
  togglingDeveloper.value = true;
  notice.value = null;
  try {
    const result = await api.settings.update({ developer_mode: next });
    store.settings.value = result.settings;
    notice.value = next
      ? t("globalSystem.developerModeOnNotice")
      : t("globalSystem.developerModeOffNotice");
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
    <SettingRow
      :title="t('globalSystem.developerModeLabel')"
      :description="t('globalSystem.developerModeDesc')"
    >
      <Checkbox
        id="cogx-global-developer-mode"
        :model-value="developerMode"
        :disabled="loading || togglingDeveloper"
        @update:model-value="toggleDeveloperMode($event === true)"
      />
    </SettingRow>
    <SectionCard
      block="cogx-page-global-system__coming-card"
      :title="t('globalSystem.comingTitle')"
      :description="t('globalSystem.comingDesc')"
    >
      <div class="cogx-page-global-system__coming-list flex flex-col gap-3">
        <div
          v-for="item in comingSoonItems"
          :key="item.key"
          class="cogx-page-global-system__coming-item flex items-start justify-between gap-3 rounded-lg border border-border/70 bg-muted/20 px-3 py-2"
        >
          <div class="cogx-page-global-system__coming-body min-w-0">
            <p class="cogx-page-global-system__coming-title text-sm font-medium text-foreground">
              {{ item.title }}
            </p>
            <p class="cogx-page-global-system__coming-desc text-xs text-muted-foreground">
              {{ item.desc }}
            </p>
          </div>
          <Badge variant="secondary">{{ t("globalSystem.comingSoon") }}</Badge>
        </div>
      </div>
    </SectionCard>
  </PageShell>
</template>
