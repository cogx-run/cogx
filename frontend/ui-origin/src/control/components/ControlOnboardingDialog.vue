<script setup lang="ts">
// 控制中心引导页弹窗：无已登记工作区时默认展示；四行入口（登记工作区、询问 AI 助手、选择主题、语言选择）与右上角关闭按钮。
import { setNotice } from "@src/control/toast";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import { errorMessage } from "@cogx/ui-api";
import { switchLanguage } from "@src/i18n/host-language";
import { LANGUAGE_NAMES, SUPPORTED_LANGUAGES, currentLanguage } from "@src/i18n";
import logoUrl from "@src/assets/cogx-logo.png";
import { PhX } from "@phosphor-icons/vue";
import { Button } from "@src/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@src/components/ui/dialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { useControlStore } from "@src/control/context";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const open = computed(() => store.guideOpen.value);
const busy = ref(false);
const switching = ref(false);
const version = __COGX_VERSION__;

// 语言下拉框双向绑定：选中后立即写入全局设置并同步全部窗口。
const language = computed<UiLanguage>({
  get: () => currentLanguage.value,
  set: (value) => {
    void chooseLanguage(value);
  },
});

// 关闭引导页弹窗。
function close(): void {
  store.closeGuide();
}

// 弹窗开关同步：仅处理关闭请求，打开由 store.openGuide 控制。
function onOpenChange(next: boolean): void {
  if (!next) {
    close();
  }
}

// 选择目录登记并启动工作区：与工作区管理页的登记流程一致，成功后关闭引导页。
async function chooseWorkspace(): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    const picked = await api.dialog.pick_directory({ title: t("globalWorkspaces.pickDirTitle") });
    const path = picked.path;
    if (path === null || path.length === 0) {
      return;
    }
    const created = await api.workspace.create({ path });
    await api.workspace.open({ workspace_id: created.workspace_id });
    await store.refreshWorkspaces(created.workspace_id);
    close();
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

// 关闭引导页并跳转到全局管理指定菜单。
function goGlobal(menu: string): void {
  close();
  store.switchDomain("global", null, menu);
}

// 切换界面语言：写入设置后所有窗口、托盘与插件即时同步。
async function chooseLanguage(next: UiLanguage): Promise<void> {
  if (switching.value || next === currentLanguage.value) {
    return;
  }
  switching.value = true;
  try {
    await switchLanguage(store.client, next);
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    switching.value = false;
  }
}
</script>

<template>
  <Dialog :open="open" @update:open="onOpenChange">
    <DialogContent :show-close-button="false" class="cogx-onboarding-dialog gap-0 p-0 sm:max-w-md">
      <button
        type="button"
        class="cogx-onboarding-dialog__close-button cogx-hover cogx-hover--subtle absolute top-3 right-3 flex size-7 items-center justify-center rounded-md text-muted-foreground"
        :title="t('onboarding.close')"
        :aria-label="t('onboarding.close')"
        @click="close"
      >
        <PhX class="size-4" aria-hidden="true" />
      </button>
      <div class="cogx-onboarding-dialog__body flex flex-col items-center px-8 pt-10 pb-8">
        <img
          class="cogx-onboarding-dialog__logo size-24 object-contain"
          :src="logoUrl"
          alt="CogX"
        />
        <p class="cogx-onboarding-dialog__version mt-2 text-xs text-muted-foreground">
          v{{ version }}
        </p>
        <div class="cogx-onboarding-dialog__rows mt-7 flex w-full flex-col">
          <div
            class="cogx-onboarding-dialog__row flex items-center justify-between gap-4 border-b border-border/60 py-3.5"
          >
            <div class="cogx-onboarding-dialog__row-text flex min-w-0 flex-col gap-0.5">
              <span class="cogx-onboarding-dialog__row-title text-sm font-medium text-foreground">
                {{ t("onboarding.workspaceTitle") }}
              </span>
              <span class="cogx-onboarding-dialog__row-desc text-xs text-muted-foreground">
                {{ t("onboarding.workspaceDesc") }}
              </span>
            </div>
            <Button
              variant="outline"
              size="sm"
              bem="cogx-onboarding-dialog__choose-dir-button"
              class="shrink-0"
              :loading="busy"
              :disabled="busy"
              @click="chooseWorkspace"
            >
              {{ t("globalWorkspaces.chooseDir") }}
            </Button>
          </div>
          <div
            class="cogx-onboarding-dialog__row flex items-center justify-between gap-4 border-b border-border/60 py-3.5"
          >
            <span class="cogx-onboarding-dialog__row-title text-sm font-medium text-foreground">
              {{ t("onboarding.helperTitle") }}
            </span>
            <Button
              variant="outline"
              size="sm"
              bem="cogx-onboarding-dialog__helper-button"
              class="shrink-0"
              @click="goGlobal('helper')"
            >
              {{ t("onboarding.helperAction") }}
            </Button>
          </div>
          <div
            class="cogx-onboarding-dialog__row flex items-center justify-between gap-4 border-b border-border/60 py-3.5"
          >
            <span class="cogx-onboarding-dialog__row-title text-sm font-medium text-foreground">
              {{ t("onboarding.themeTitle") }}
            </span>
            <Button
              variant="outline"
              size="sm"
              bem="cogx-onboarding-dialog__theme-button"
              class="shrink-0"
              @click="goGlobal('appearance')"
            >
              {{ t("onboarding.themeAction") }}
            </Button>
          </div>
          <div class="cogx-onboarding-dialog__row flex items-center justify-between gap-4 py-3.5">
            <span class="cogx-onboarding-dialog__row-title text-sm font-medium text-foreground">
              {{ t("onboarding.languageTitle") }}
            </span>
            <Select v-model="language" :disabled="switching">
              <SelectTrigger
                size="sm"
                class="cogx-onboarding-dialog__language-select w-32 shrink-0"
                :aria-label="t('onboarding.languageTitle')"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem v-for="item in SUPPORTED_LANGUAGES" :key="item" :value="item">
                  {{ LANGUAGE_NAMES[item] }}
                </SelectItem>
              </SelectContent>
            </Select>
          </div>
        </div>
      </div>
      <DialogTitle class="sr-only">{{ t("onboarding.title") }}</DialogTitle>
      <DialogDescription class="sr-only">{{ t("onboarding.workspaceDesc") }}</DialogDescription>
    </DialogContent>
  </Dialog>
</template>
