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

async function removeTheme(theme: ThemeView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || busy.value || theme.source !== "local") {
    return;
  }
  if (!window.confirm(t("workspaceTheme.confirmDelete", { title: theme.title }))) {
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
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("workspaceTheme.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("workspaceTheme.desc") }}</p>
    <p v-if="notice !== null" class="text-xs text-sky-600">{{ notice }}</p>

    <label class="flex items-center gap-2 text-xs text-slate-800">
      <input
        type="radio"
        name="cogx-workspace-theme"
        value=""
        :checked="activeTheme === ''"
        :disabled="busy"
        @change="chooseTheme('')"
      />
      <span>{{ t("appearance.noTheme") }}</span>
    </label>
    <div
      v-for="theme in themes"
      :key="theme.theme_id"
      class="flex flex-wrap items-center gap-2 rounded border border-slate-200 px-2 py-1.5 text-xs"
      :class="isCompatible(theme) ? 'bg-white' : 'bg-slate-100 text-slate-400'"
    >
      <label class="flex min-w-0 flex-1 items-center gap-2">
        <input
          type="radio"
          name="cogx-workspace-theme"
          :value="theme.theme_id"
          :checked="theme.theme_id === activeTheme"
          :disabled="busy || !isCompatible(theme)"
          @change="chooseTheme(theme.theme_id)"
        />
        <span class="truncate font-medium">{{ theme.title }}</span>
        <span class="truncate text-slate-400">{{ theme.theme_id }}</span>
        <span v-if="!isCompatible(theme)" class="rounded bg-slate-200 px-1 text-[10px]">
          {{ t("appearance.incompatible") }}
        </span>
      </label>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-400"
        @click="showReadme(theme.theme_id)"
      >
        {{ t("appearance.readme") }}
      </button>
      <button
        v-if="theme.source !== 'local'"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-400"
        :disabled="busy"
        @click="cloneTheme(theme)"
      >
        {{ t("appearance.clone") }}
      </button>
      <button
        v-if="theme.source === 'local'"
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-0.5 text-[11px] text-rose-600 hover:border-rose-500"
        :disabled="busy"
        @click="removeTheme(theme)"
      >
        {{ t("appearance.delete") }}
      </button>
    </div>

    <ThemeScheduleEditor
      v-if="selectedWorkspaceId !== null"
      :schedule="schedule"
      :themes="themes.filter(isCompatible)"
      :submit="saveSchedule"
    />
    <ThemeReadmePanel v-if="readme !== null" :readme="readme" />
  </section>
</template>
