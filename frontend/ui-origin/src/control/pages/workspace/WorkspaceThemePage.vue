<script setup lang="ts">
// 工作区 → 主题管理：给当前工作区选择主题，克隆全局/内置主题为私有主题，删除私有主题。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import { errorMessage } from "@cogx/ui-api";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useControlStore } from "@src/control/context";
import { isThemeCompatible } from "@src/ui/theme-model";
import { Button } from "@src/components/ui/button";
import { RadioGroup } from "@src/components/ui/radio-group";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import ThemeCard from "@src/control/components/ThemeCard.vue";
import ThemeReadmePanel from "@src/control/components/ThemeReadmePanel.vue";
import ThemeScheduleEditor from "@src/control/components/ThemeScheduleEditor.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const {
  selectedWorkspace,
  selectedWorkspaceId,
  themes,
  themeBasePreview: basePreview,
  settings,
} = store;

const activeUi = computed(() => settings.value?.ui ?? "");
const readme = ref<PluginReadme | null>(null);
const notice = useToastNotice();
const busy = ref(false);
const readingId = ref<string | null>(null);
const pendingDelete = ref<ThemeView | null>(null);

const activeTheme = computed<string>(() => selectedWorkspace.value?.preferences.theme ?? "");
const emptySchedule: ThemeScheduleConfig = { enabled: false, rules: [] };
const schedule = computed<ThemeScheduleConfig>(
  () => selectedWorkspace.value?.preferences.theme_schedule ?? emptySchedule,
);

function isCompatible(theme: ThemeView): boolean {
  return isThemeCompatible(theme, activeUi.value);
}

async function refresh(): Promise<void> {
  notice.value = null;
  await Promise.all([store.refreshThemes(), store.refreshSettings()]);
}

async function chooseTheme(themeId: string): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || busy.value) {
    return;
  }
  if (themeId !== "") {
    const theme = themes.value.find((item) => item.theme_id === themeId);
    if (theme === undefined || !isCompatible(theme)) {
      return;
    }
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.theme.select({ workspace_id: workspaceId, theme: themeId });
    await store.refreshWorkspaces(workspaceId);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

async function cloneTheme(theme: ThemeView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || busy.value || theme.source === "local") {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.theme.clone({ workspace_id: workspaceId, theme_id: theme.theme_id });
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

function askDelete(theme: ThemeView): void {
  if (theme.source !== "local" || busy.value) {
    return;
  }
  pendingDelete.value = theme;
}

async function confirmDelete(): Promise<void> {
  const theme = pendingDelete.value;
  pendingDelete.value = null;
  const workspaceId = selectedWorkspaceId.value;
  if (theme === null || workspaceId === null) {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.theme.delete({ workspace_id: workspaceId, theme_id: theme.theme_id });
    await store.refreshWorkspaces(workspaceId);
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

async function showReadme(themeId: string): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || readingId.value !== null) {
    return;
  }
  readingId.value = themeId;
  notice.value = null;
  try {
    const detail = await api.theme.detail({ workspace_id: workspaceId, theme_id: themeId });
    readme.value = detail.readme;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    readingId.value = null;
  }
}

async function saveSchedule(next: ThemeScheduleConfig): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await api.theme.schedule.save({ workspace_id: workspaceId, schedule: next });
  await store.refreshWorkspaces(workspaceId);
}

watch(selectedWorkspaceId, () => {
  readme.value = null;
});
</script>

<template>
  <PageShell
    block="cogx-page-workspace-theme"
    :title="t('workspaceTheme.title')"
    :description="t('workspaceTheme.desc')"
  >
    <SectionCard
      v-if="selectedWorkspaceId !== null"
      block="cogx-page-workspace-theme__schedule-card"
    >
      <ThemeScheduleEditor
        :schedule="schedule"
        :themes="themes.filter(isCompatible)"
        :submit="saveSchedule"
      />
    </SectionCard>
    <SectionCard block="cogx-page-workspace-theme__list-card">
      <RadioGroup
        :model-value="activeTheme"
        class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4"
        @update:model-value="(value) => chooseTheme(String(value))"
      >
        <ThemeCard
          v-if="basePreview !== null"
          radio-id="cogx-workspace-theme-none"
          value=""
          :preview="basePreview"
          :title="t('appearance.defaultThemeTitle')"
          :description="t('appearance.defaultThemeDesc')"
          :selected="activeTheme === ''"
        />
        <ThemeCard
          v-for="theme in themes"
          :key="theme.theme_id"
          :radio-id="`cogx-workspace-theme-${theme.theme_id}`"
          :value="theme.theme_id"
          :preview="theme.preview"
          :title="theme.title"
          :subtitle="theme.theme_id"
          :description="theme.description"
          :selected="activeTheme === theme.theme_id"
          :incompatible="!isCompatible(theme)"
        >
          <template #actions>
            <Button
              variant="outline"
              size="xs"
              bem="cogx-page-workspace-theme__readme-button"
              :loading="readingId === theme.theme_id"
              @click.stop="showReadme(theme.theme_id)"
            >
              {{ t("appearance.readme") }}
            </Button>
            <Button
              v-if="theme.source !== 'local'"
              variant="outline"
              size="xs"
              bem="cogx-page-workspace-theme__clone-button"
              @click.stop="cloneTheme(theme)"
            >
              {{ t("appearance.clone") }}
            </Button>
            <Button
              v-if="theme.source === 'local'"
              variant="destructive"
              size="xs"
              bem="cogx-page-workspace-theme__delete-button"
              @click.stop="askDelete(theme)"
            >
              {{ t("appearance.delete") }}
            </Button>
          </template>
        </ThemeCard>
      </RadioGroup>
    </SectionCard>
    <SectionCard v-if="readme !== null" block="cogx-page-workspace-theme__readme-card">
      <ThemeReadmePanel :readme="readme" />
    </SectionCard>
    <ConfirmDialog
      :open="pendingDelete !== null"
      :title="t('appearance.delete')"
      :description="
        pendingDelete !== null
          ? t('workspaceTheme.confirmDelete', { title: pendingDelete.title })
          : ''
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
