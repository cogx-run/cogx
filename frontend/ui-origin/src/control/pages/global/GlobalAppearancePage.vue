<script setup lang="ts">
// 全局管理 → 主题与界面：切换 UI、给控制中心选择主题、管理全局主题。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import { errorMessage } from "@cogx/ui-api";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useControlStore } from "@src/control/context";
import { isThemeCompatible } from "@src/ui/theme-model";
import { Button } from "@src/components/ui/button";
import { Item } from "@src/components/ui/item";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import ThemeCard from "@src/control/components/ThemeCard.vue";
import ThemeReadmePanel from "@src/control/components/ThemeReadmePanel.vue";
import ThemeScheduleEditor from "@src/control/components/ThemeScheduleEditor.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const uis = ref<UiView[]>([]);
const themes = ref<ThemeView[]>([]);
const basePreview = ref<ThemePreviewView | null>(null);
const activeUi = ref("");
const activeTheme = ref("");
const schedule = ref<ThemeScheduleConfig>({ enabled: false, rules: [] });
const readme = ref<PluginReadme | null>(null);
const notice = useToastNotice();
const busy = ref(false);
const readingId = ref<string | null>(null);
const pendingDelete = ref<ThemeView | null>(null);

function isCompatible(theme: ThemeView): boolean {
  return isThemeCompatible(theme, activeUi.value);
}

async function refresh(): Promise<void> {
  notice.value = null;
  try {
    const [uiList, themeList, settingsResult] = await Promise.all([
      api.ui.list(),
      api.theme.list(),
      api.settings.get(),
    ]);
    uis.value = uiList.uis;
    themes.value = themeList.themes;
    basePreview.value = themeList.base_preview;
    activeUi.value = settingsResult.settings.ui;
    activeTheme.value = settingsResult.settings.theme;
    schedule.value = settingsResult.settings.theme_schedule;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function saveSchedule(next: ThemeScheduleConfig): Promise<void> {
  const result = await api.theme.schedule.set({ schedule: next });
  schedule.value = result.schedule;
}

async function chooseUi(uiId: string): Promise<void> {
  if (busy.value || uiId === activeUi.value) {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.ui.set({ ui_id: uiId });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

async function chooseTheme(themeId: string): Promise<void> {
  if (busy.value || !isCompatibleThemeId(themeId)) {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.theme.set({ theme: themeId });
    activeTheme.value = themeId;
    notice.value = t("appearance.saved");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

function isCompatibleThemeId(themeId: string): boolean {
  if (themeId === "") {
    return true;
  }
  const theme = themes.value.find((item) => item.theme_id === themeId);
  return theme !== undefined && isCompatible(theme);
}

async function showReadme(themeId: string): Promise<void> {
  if (readingId.value !== null) {
    return;
  }
  readingId.value = themeId;
  notice.value = null;
  try {
    const detail = await api.theme.detail({ theme_id: themeId });
    readme.value = detail.readme;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    readingId.value = null;
  }
}

function askDelete(theme: ThemeView): void {
  if (theme.source === "built-in" || busy.value) {
    return;
  }
  pendingDelete.value = theme;
}

async function confirmDelete(): Promise<void> {
  const theme = pendingDelete.value;
  pendingDelete.value = null;
  if (theme === null) {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.theme.delete({ theme_id: theme.theme_id });
    await refresh();
    notice.value = t("appearance.deleted");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

useActivePage({ domain: "global", menu: "appearance", refresh });
</script>

<template>
  <PageShell :title="t('appearance.title')" :description="t('appearance.desc')">
    <SectionCard :title="t('appearance.uiSection')">
      <RadioGroup
        :model-value="activeUi"
        class="flex flex-col gap-2"
        @update:model-value="(value) => chooseUi(String(value))"
      >
        <Item v-for="ui in uis" :key="ui.ui_id" variant="outline" size="sm" class="gap-3">
          <RadioGroupItem :id="`cogx-ui-${ui.ui_id}`" :value="ui.ui_id" :disabled="busy" />
          <label :for="`cogx-ui-${ui.ui_id}`" class="flex min-w-0 flex-1 cursor-pointer flex-col">
            <span class="text-sm font-medium text-foreground">{{ ui.title }}</span>
            <span class="text-xs text-muted-foreground">{{ ui.ui_id }} · v{{ ui.version }}</span>
          </label>
        </Item>
      </RadioGroup>
    </SectionCard>
    <SectionCard>
      <ThemeScheduleEditor
        :schedule="schedule"
        :themes="themes.filter(isCompatible)"
        :submit="saveSchedule"
      />
    </SectionCard>
    <SectionCard :title="t('appearance.themeSection')">
      <RadioGroup
        :model-value="activeTheme"
        class="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3"
        @update:model-value="(value) => chooseTheme(String(value))"
      >
        <ThemeCard
          v-if="basePreview !== null"
          radio-id="cogx-theme-none"
          value=""
          :preview="basePreview"
          :title="t('appearance.defaultThemeTitle')"
          :description="t('appearance.defaultThemeDesc')"
          :selected="activeTheme === ''"
          :disabled="busy"
        />
        <ThemeCard
          v-for="theme in themes"
          :key="theme.theme_id"
          :radio-id="`cogx-theme-${theme.theme_id}`"
          :value="theme.theme_id"
          :preview="theme.preview"
          :title="theme.title"
          :subtitle="theme.theme_id"
          :description="theme.description"
          :selected="activeTheme === theme.theme_id"
          :incompatible="!isCompatible(theme)"
          :disabled="busy"
        >
          <template #actions>
            <Button
              variant="outline"
              size="xs"
              :loading="readingId === theme.theme_id"
              @click.stop="showReadme(theme.theme_id)"
            >
              {{ t("appearance.readme") }}
            </Button>
            <Button
              v-if="theme.source !== 'built-in'"
              variant="destructive"
              size="xs"
              :disabled="busy"
              @click.stop="askDelete(theme)"
            >
              {{ t("appearance.delete") }}
            </Button>
          </template>
        </ThemeCard>
      </RadioGroup>
    </SectionCard>
    <SectionCard v-if="readme !== null">
      <ThemeReadmePanel :readme="readme" />
    </SectionCard>
    <ConfirmDialog
      :open="pendingDelete !== null"
      :title="t('appearance.delete')"
      :description="
        pendingDelete !== null ? t('appearance.confirmDelete', { title: pendingDelete.title }) : ''
      "
      :confirm-text="t('appearance.delete')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingDelete = null;
          }
        }
      "
      @confirm="confirmDelete"
    />
  </PageShell>
</template>
