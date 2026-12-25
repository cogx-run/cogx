<script setup lang="ts">
// 全局管理 → 主题与界面：切换 UI、给控制中心选择主题、管理全局主题。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { UiView } from "@cogx/shared/types/UiView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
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

const compatibleThemes = computed<ThemeView[]>(() => {
  return themes.value;
});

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

async function removeTheme(theme: ThemeView): Promise<void> {
  if (theme.source === "built-in" || busy.value) {
    return;
  }
  if (!window.confirm(t("appearance.confirmDelete", { title: theme.title }))) {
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

onMounted(() => {
  void refresh();
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("appearance.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("appearance.desc") }}</p>
    <p v-if="notice !== null" class="text-xs text-sky-600">{{ notice }}</p>

    <div class="flex flex-col gap-2">
      <h3 class="text-xs font-semibold text-slate-700">{{ t("appearance.uiSection") }}</h3>
      <label
        v-for="ui in uis"
        :key="ui.ui_id"
        class="flex items-center gap-2 text-xs text-slate-800"
      >
        <input
          type="radio"
          name="cogx-ui"
          :value="ui.ui_id"
          :checked="ui.ui_id === activeUi"
          :disabled="busy"
          @change="chooseUi(ui.ui_id)"
        />
        <span class="font-medium">{{ ui.title }}</span>
        <span class="text-slate-400">{{ ui.ui_id }} · v{{ ui.version }}</span>
      </label>
    </div>

    <div class="flex flex-col gap-2">
      <h3 class="text-xs font-semibold text-slate-700">{{ t("appearance.themeSection") }}</h3>
      <label class="flex items-center gap-2 text-xs text-slate-800">
        <input
          type="radio"
          name="cogx-theme"
          value=""
          :checked="activeTheme === ''"
          :disabled="busy"
          @change="chooseTheme('')"
        />
        <span>{{ t("appearance.noTheme") }}</span>
      </label>
      <div
        v-for="theme in compatibleThemes"
        :key="theme.theme_id"
        class="flex flex-wrap items-center gap-2 rounded border border-slate-200 px-2 py-1.5 text-xs"
        :class="isCompatible(theme) ? 'bg-white' : 'bg-slate-100 text-slate-400'"
      >
        <label class="flex min-w-0 flex-1 items-center gap-2">
          <input
            type="radio"
            name="cogx-theme"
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
          v-if="theme.source !== 'built-in'"
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-0.5 text-[11px] text-rose-600 hover:border-rose-500"
          :disabled="busy"
          @click="removeTheme(theme)"
        >
          {{ t("appearance.delete") }}
        </button>
      </div>
    </div>

    <ThemeScheduleEditor
      :schedule="schedule"
      :themes="themes.filter(isCompatible)"
      :submit="saveSchedule"
    />
    <ThemeReadmePanel v-if="readme !== null" :readme="readme" />
  </section>
</template>
