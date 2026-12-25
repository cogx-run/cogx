<script setup lang="ts">
// 工作区 → 主题管理：给当前工作区选择主题，克隆全局/内置主题为私有主题，删除私有主题。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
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
const { selectedWorkspace, selectedWorkspaceId } = store;

const themes = ref<ThemeView[]>([]);
const activeUi = ref("");
const readme = ref<PluginReadme | null>(null);
const notice = ref<string | null>(null);
const busy = ref(false);
const pendingDelete = ref<ThemeView | null>(null);

const activeTheme = computed<string>(() => selectedWorkspace.value?.preferences.theme ?? "");
const emptySchedule: ThemeScheduleConfig = { enabled: false, rules: [] };
const schedule = computed<ThemeScheduleConfig>(
  () => selectedWorkspace.value?.preferences.theme_schedule ?? emptySchedule,
);

function isCompatible(theme: ThemeView): boolean {
  return theme.ui.includes("*") || theme.ui.includes(activeUi.value);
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
    themes.value = [...themeList.themes].sort((left, right) =>
      left.theme_id.localeCompare(right.theme_id),
    );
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
  if (workspaceId === null) {
    return;
  }
  notice.value = null;
  try {
    const detail = await api.theme.detail({ workspace_id: workspaceId, theme_id: themeId });
    readme.value = detail.readme;
  } catch (error) {
    notice.value = errorMessage(error);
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
    <p v-if="notice !== null" class="text-sm text-muted-foreground">{{ notice }}</p>
    <SectionCard>
      <RadioGroup
        :model-value="activeTheme"
        class="flex flex-col gap-2"
        @update:model-value="(value) => chooseTheme(String(value))"
      >
        <div class="flex items-center gap-3 rounded-lg border border-border px-3 py-2">
          <RadioGroupItem id="cogx-workspace-theme-none" value="" :disabled="busy" />
          <label for="cogx-workspace-theme-none" class="cursor-pointer text-sm text-foreground">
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
            :id="`cogx-workspace-theme-${theme.theme_id}`"
            :value="theme.theme_id"
            :disabled="busy || !isCompatible(theme)"
          />
          <label
            :for="`cogx-workspace-theme-${theme.theme_id}`"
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
            v-if="theme.source !== 'local'"
            variant="outline"
            size="sm"
            :disabled="busy"
            @click="cloneTheme(theme)"
          >
            {{ t("appearance.clone") }}
          </Button>
          <Button
            v-if="theme.source === 'local'"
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
        v-if="selectedWorkspaceId !== null"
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
