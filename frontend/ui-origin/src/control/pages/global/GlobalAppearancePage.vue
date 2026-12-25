<script setup lang="ts">
// 全局管理 → 主题与界面：切换 UI、给控制中心选择主题、管理全局主题。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import { errorMessage } from "@cogx/ui-api";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useControlStore } from "@src/control/context";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import ThemeReadmePanel from "@src/control/components/ThemeReadmePanel.vue";
import ThemeScheduleEditor from "@src/control/components/ThemeScheduleEditor.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const uis = ref<UiView[]>([]);
const themes = ref<ThemeView[]>([]);
const activeUi = ref("");
const activeTheme = ref("");
const schedule = ref<ThemeScheduleConfig>({ enabled: false, rules: [] });
const readme = ref<PluginReadme | null>(null);
const notice = ref<string | null>(null);
const busy = ref(false);
const pendingDelete = ref<ThemeView | null>(null);

function isCompatible(theme: ThemeView): boolean {
  return theme.ui.includes("*") || theme.ui.includes(activeUi.value);
}

async function refresh(): Promise<void> {
  notice.value = null;
  try {
    const [uiList, themeList, settingsResult] = await Promise.all([
      api.ui.list(),
      api.theme.list(),
      api.settings.get(),
    ]);
    uis.value = [...uiList.uis].sort((left, right) => left.ui_id.localeCompare(right.ui_id));
    themes.value = [...themeList.themes].sort((left, right) =>
      left.theme_id.localeCompare(right.theme_id),
    );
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
  notice.value = null;
  try {
    const detail = await api.theme.detail({ theme_id: themeId });
    readme.value = detail.readme;
  } catch (error) {
    notice.value = errorMessage(error);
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
    <p v-if="notice !== null" class="text-sm text-muted-foreground">{{ notice }}</p>
    <SectionCard :title="t('appearance.uiSection')">
      <RadioGroup
        :model-value="activeUi"
        class="flex flex-col gap-2"
        @update:model-value="(value) => chooseUi(String(value))"
      >
        <div
          v-for="ui in uis"
          :key="ui.ui_id"
          class="flex items-center gap-3 rounded-lg border border-border px-3 py-2"
        >
          <RadioGroupItem :id="`cogx-ui-${ui.ui_id}`" :value="ui.ui_id" :disabled="busy" />
          <label :for="`cogx-ui-${ui.ui_id}`" class="flex min-w-0 flex-1 cursor-pointer flex-col">
            <span class="text-sm font-medium text-foreground">{{ ui.title }}</span>
            <span class="text-xs text-muted-foreground">{{ ui.ui_id }} · v{{ ui.version }}</span>
          </label>
        </div>
      </RadioGroup>
    </SectionCard>
    <SectionCard :title="t('appearance.themeSection')">
      <RadioGroup
        :model-value="activeTheme"
        class="flex flex-col gap-2"
        @update:model-value="(value) => chooseTheme(String(value))"
      >
        <div class="flex items-center gap-3 rounded-lg border border-border px-3 py-2">
          <RadioGroupItem id="cogx-theme-none" value="" :disabled="busy" />
          <label for="cogx-theme-none" class="cursor-pointer text-sm text-foreground">
            {{ t("appearance.noTheme") }}
          </label>
        </div>
        <div
          v-for="theme in themes"
          :key="theme.theme_id"
          class="flex flex-wrap items-center gap-2 rounded-lg border border-border px-3 py-2"
          :class="isCompatible(theme) ? 'bg-card' : 'bg-muted/50 opacity-70'"
        >
          <RadioGroupItem
            :id="`cogx-theme-${theme.theme_id}`"
            :value="theme.theme_id"
            :disabled="busy || !isCompatible(theme)"
          />
          <label
            :for="`cogx-theme-${theme.theme_id}`"
            class="flex min-w-0 flex-1 cursor-pointer flex-col gap-0.5"
          >
            <span class="flex flex-wrap items-center gap-2">
              <span class="truncate text-sm font-medium text-foreground">{{ theme.title }}</span>
              <span class="truncate text-xs text-muted-foreground">{{ theme.theme_id }}</span>
              <Badge v-if="!isCompatible(theme)" variant="secondary">
                {{ t("appearance.incompatible") }}
              </Badge>
            </span>
            <span
              v-if="theme.description.length > 0"
              class="truncate text-xs text-muted-foreground"
            >
              {{ theme.description }}
            </span>
          </label>
          <Button variant="outline" size="sm" @click="showReadme(theme.theme_id)">
            {{ t("appearance.readme") }}
          </Button>
          <Button
            v-if="theme.source !== 'built-in'"
            variant="destructive"
            size="sm"
            :disabled="busy"
            @click="askDelete(theme)"
          >
            {{ t("appearance.delete") }}
          </Button>
        </div>
      </RadioGroup>
    </SectionCard>
    <SectionCard>
      <ThemeScheduleEditor
        :schedule="schedule"
        :themes="themes.filter(isCompatible)"
        :submit="saveSchedule"
      />
      <ThemeReadmePanel v-if="readme !== null" :readme="readme" />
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
