<script setup lang="ts">
// 全局管理 → 界面语言：以卡片展示具体语言选项，切换后立即同步窗口、托盘与插件。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import { errorMessage } from "@cogx/ui-api";
import { switchLanguage } from "@src/i18n/host-language";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { LANGUAGE_NAMES, SUPPORTED_LANGUAGES, currentLanguage } from "@src/i18n";
import { Card, CardContent } from "@src/components/ui/card";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const notice = useToastNotice();
const switching = ref(false);

const current = computed<UiLanguage>(() => currentLanguage.value);

// 切换界面语言：写入 Rust 存储并刷新 vue-i18n 与托盘/窗口文案。
async function choose(language: UiLanguage): Promise<void> {
  if (switching.value || language === current.value) {
    return;
  }
  switching.value = true;
  notice.value = null;
  try {
    await switchLanguage(store.client, language);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    switching.value = false;
  }
}
</script>

<template>
  <PageShell
    block="cogx-page-global-language"
    :title="t('language.title')"
    :description="t('language.desc')"
  >
    <SectionCard block="cogx-page-global-language__language-card">
      <p class="cogx-page-global-language__current text-sm font-medium text-foreground">
        {{ t("language.current", { language: LANGUAGE_NAMES[current] }) }}
      </p>
      <div class="cogx-page-global-language__language-list">
        <RadioGroup
          :model-value="current"
          class="grid gap-2 sm:grid-cols-2"
          :disabled="switching"
          @update:model-value="(value) => choose(value as UiLanguage)"
        >
          <Card
            v-for="language in SUPPORTED_LANGUAGES"
            :key="language"
            bem="cogx-page-global-language__language-option"
            class="cursor-pointer py-4 transition-colors"
            :class="
              current === language
                ? 'border-primary bg-primary/5 ring-2 ring-primary/30'
                : 'border-border/70 bg-card/80'
            "
            @click="choose(language)"
          >
            <CardContent class="flex items-center gap-3 px-4">
              <RadioGroupItem :id="`cogx-language-${language}`" :value="language" />
              <span class="cogx-page-global-language__option-text flex min-w-0 flex-col">
                <span
                  class="cogx-page-global-language__option-name text-sm font-medium text-foreground"
                  >{{ LANGUAGE_NAMES[language] }}</span
                >
                <span
                  class="cogx-page-global-language__option-code text-xs text-muted-foreground"
                  >{{ language }}</span
                >
              </span>
            </CardContent>
          </Card>
        </RadioGroup>
      </div>
      <p class="cogx-page-global-language__note text-xs text-muted-foreground">
        {{ t("language.note") }}
      </p>
    </SectionCard>
  </PageShell>
</template>
