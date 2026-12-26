<script setup lang="ts">
// 工作区 → 主题管理：给当前工作区选择主题，克隆全局/内置主题为私有主题，删除私有主题。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import { errorMessage } from "@cogx/ui-api";
import { useActivePage } from "@src/control/composables/useActivePage";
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
const { selectedWorkspace, selectedWorkspaceId } = store;

const themes = ref<ThemeView[]>([]);
const basePreview = ref<ThemePreviewView | null>(null);
const activeUi = ref("");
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
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    themes.value = [];
    return;
  }
  notice.value = null;
  try {
    const [themeList, settingsResult] = await Promise.all([
      api.theme.list({ workspace_id: workspaceId }),
      api.settings.get(),
    ]);
    themes.value = themeList.themes;
    basePreview.value = themeList.base_preview;
    activeUi.value = settingsResult.settings.ui;
  } catch (error) {
    notice.value = errorMessage(error);
  }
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
    await api.theme.set({ workspace_id: workspaceId, theme: themeId });
    await store.refreshWorkspaces(workspaceId);
    notice.value = t("workspaceTheme.saved");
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
    notice.value = t("workspaceTheme.cloned");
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
    notice.value = t("workspaceTheme.deleted");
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
  await api.theme.schedule.set({ workspace_id: workspaceId, schedule: next });
  await store.refreshWorkspaces(workspaceId);
}

watch(selectedWorkspaceId, () => {
  readme.value = null;
  void refresh();
});

useActivePage({
  domain: "workspace",
  menu: "theme",
  refresh,
  pushEvents: ["plugins-changed"],
});
</script>

<template>
  <PageShell :title="t('workspaceTheme.title')" :description="t('workspaceTheme.desc')">
    <SectionCard v-if="selectedWorkspaceId !== null">
      <ThemeScheduleEditor
        :schedule="schedule"
        :themes="themes.filter(isCompatible)"
        :submit="saveSchedule"
      />
    </SectionCard>
    <SectionCard>
      <RadioGroup
        :model-value="activeTheme"
        class="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3"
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
          :disabled="busy"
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
              v-if="theme.source !== 'local'"
              variant="outline"
              size="xs"
              :disabled="busy"
              @click.stop="cloneTheme(theme)"
            >
              {{ t("appearance.clone") }}
            </Button>
            <Button
              v-if="theme.source === 'local'"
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
