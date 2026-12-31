<script setup lang="ts">
// 全局管理 → 主题与UI：切换 UI、给控制中心选择主题、管理全局主题。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import { errorMessage } from "@cogx/ui-api";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { useControlStore } from "@src/control/context";
import { isThemeCompatible } from "@src/ui/theme-model";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import ThemeCard from "@src/control/components/ThemeCard.vue";
import ThemeScheduleEditor from "@src/control/components/ThemeScheduleEditor.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { uis, globalThemes: themes, globalThemeBasePreview: basePreview, settings } = store;

const activeUi = computed(() => settings.value?.ui ?? "");
const activeTheme = computed(() => settings.value?.theme ?? "");
const emptySchedule: ThemeScheduleConfig = { enabled: false, rules: [] };
const schedule = computed<ThemeScheduleConfig>(
  () => settings.value?.theme_schedule ?? emptySchedule,
);
const notice = useToastNotice();
const busy = ref(false);
const readingId = ref<string | null>(null);
const pendingDelete = ref<ThemeView | null>(null);

function isCompatible(theme: ThemeView): boolean {
  return isThemeCompatible(theme, activeUi.value);
}

async function saveSchedule(next: ThemeScheduleConfig): Promise<void> {
  await api.theme.save_schedule({ schedule: next });
  await store.refreshSettings();
}

async function chooseUi(uiId: string): Promise<void> {
  if (busy.value || uiId === activeUi.value) {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await api.interface.select({ ui_id: uiId });
    await store.refreshSettings();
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
    await api.theme.select({ theme: themeId });
    await Promise.all([
      store.refreshSettings(),
      store.refreshGlobalThemes(),
      store.refreshWorkspaces(store.selectedWorkspaceId.value),
    ]);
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

// 在独立说明书窗口打开主题说明书：借用当前选中或第一个工作区承载窗口令牌与主题。
async function showReadme(themeId: string, title: string): Promise<void> {
  if (readingId.value !== null) {
    return;
  }
  const workspaceId =
    store.selectedWorkspaceId.value ?? store.workspaces.value[0]?.workspace_id ?? null;
  if (workspaceId === null) {
    notice.value = t("detailPage.needWorkspace");
    return;
  }
  readingId.value = themeId;
  notice.value = null;
  try {
    await api.view.open_detail({
      workspace_id: workspaceId,
      kind: "theme",
      target_id: themeId,
      title,
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    readingId.value = null;
  }
}

// 在独立说明书窗口打开 UI 说明书：与主题说明书共用详情窗口，借用一个工作区承载窗口令牌。
async function showUiReadme(uiId: string, title: string): Promise<void> {
  if (readingId.value !== null) {
    return;
  }
  const workspaceId =
    store.selectedWorkspaceId.value ?? store.workspaces.value[0]?.workspace_id ?? null;
  if (workspaceId === null) {
    notice.value = t("detailPage.needWorkspace");
    return;
  }
  readingId.value = uiId;
  notice.value = null;
  try {
    await api.view.open_detail({
      workspace_id: workspaceId,
      kind: "ui",
      target_id: uiId,
      title,
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    readingId.value = null;
  }
}

function askDelete(theme: ThemeView): void {
  if (theme.source === "built-in" || theme.source.startsWith("mount-") || busy.value) {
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
    await Promise.all([
      store.refreshGlobalThemes(),
      store.refreshSettings(),
      store.refreshWorkspaces(store.selectedWorkspaceId.value),
    ]);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <PageShell
    block="cogx-page-global-appearance"
    :title="t('appearance.title')"
    :description="t('appearance.desc')"
  >
    <SectionCard block="cogx-page-global-appearance__ui-card" :title="t('appearance.uiSection')">
      <div class="cogx-page-global-appearance__ui-list">
        <RadioGroup
          :model-value="activeUi"
          class="grid gap-2 sm:grid-cols-2"
          @update:model-value="(value) => chooseUi(String(value))"
        >
          <Card
            v-for="ui in uis"
            :key="ui.ui_id"
            bem="cogx-page-global-appearance__ui-option"
            class="cursor-pointer py-4 transition-colors"
            :class="
              activeUi === ui.ui_id
                ? 'border-primary bg-primary/5 ring-2 ring-primary/30'
                : 'border-border/70 bg-card/80'
            "
            @click="chooseUi(ui.ui_id)"
          >
            <CardContent class="flex items-center gap-3 px-4">
              <RadioGroupItem :id="`cogx-ui-${ui.ui_id}`" :value="ui.ui_id" />
              <span class="cogx-page-global-appearance__ui-option-text flex min-w-0 flex-col">
                <span
                  class="cogx-page-global-appearance__ui-option-title text-sm font-medium text-foreground"
                  >{{ ui.title }}</span
                >
                <span
                  class="cogx-page-global-appearance__ui-option-meta text-xs text-muted-foreground"
                  >{{ ui.ui_id }} · v{{ ui.version }}</span
                >
              </span>
              <Button
                bem="cogx-page-global-appearance__ui-readme-button"
                variant="outline"
                size="xs"
                class="ml-auto shrink-0"
                :loading="readingId === ui.ui_id"
                @click.stop="showUiReadme(ui.ui_id, ui.title)"
              >
                {{ t("appearance.readme") }}
              </Button>
            </CardContent>
          </Card>
        </RadioGroup>
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-global-appearance__schedule-card">
      <ThemeScheduleEditor
        :schedule="schedule"
        :themes="themes.filter(isCompatible)"
        :submit="saveSchedule"
      />
    </SectionCard>
    <SectionCard
      block="cogx-page-global-appearance__theme-card"
      :title="t('appearance.themeSection')"
    >
      <div class="cogx-page-global-appearance__theme-list">
        <RadioGroup
          :model-value="activeTheme"
          class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4"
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
          >
            <template #actions>
              <Button
                bem="cogx-page-global-appearance__readme-button"
                variant="outline"
                size="xs"
                :loading="readingId === theme.theme_id"
                @click.stop="showReadme(theme.theme_id, theme.title)"
              >
                {{ t("appearance.readme") }}
              </Button>
              <Button
                v-if="theme.source !== 'built-in' && !theme.source.startsWith('mount-')"
                bem="cogx-page-global-appearance__delete-button"
                variant="destructive"
                size="xs"
                @click.stop="askDelete(theme)"
              >
                {{ t("appearance.delete") }}
              </Button>
            </template>
          </ThemeCard>
        </RadioGroup>
      </div>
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
