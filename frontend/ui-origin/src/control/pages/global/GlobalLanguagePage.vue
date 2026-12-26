<script setup lang="ts">
// 全局管理 → 界面语言：只提供具体语言选项，切换后立即同步窗口、托盘与作品。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import { errorMessage } from "@cogx/ui-api";
import { switchLanguage } from "@src/i18n/host-language";
import { useControlStore } from "@src/control/context";
import { LANGUAGE_NAMES, SUPPORTED_LANGUAGES, currentLanguage } from "@src/i18n";
import { Item } from "@src/components/ui/item";
import { Label } from "@src/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const notice = ref<string | null>(null);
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
    notice.value = t("language.saved", { language: LANGUAGE_NAMES[language] });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    switching.value = false;
  }
}
</script>

<template>
  <PageShell :title="t('language.title')" :description="t('language.desc')">
    <SectionCard>
      <p class="text-sm font-medium text-foreground">
        {{ t("language.current", { language: LANGUAGE_NAMES[current] }) }}
      </p>
      <p v-if="notice !== null" class="text-sm text-muted-foreground">{{ notice }}</p>
      <RadioGroup
        :model-value="current"
        class="flex flex-col gap-2"
        :disabled="switching"
        @update:model-value="(value) => choose(value as UiLanguage)"
      >
        <Item
          v-for="language in SUPPORTED_LANGUAGES"
          :key="language"
          variant="outline"
          size="sm"
          class="gap-2"
        >
          <RadioGroupItem :id="`cogx-language-${language}`" :value="language" />
          <Label :for="`cogx-language-${language}`" class="cursor-pointer text-sm font-medium">
            {{ LANGUAGE_NAMES[language] }}
          </Label>
        </Item>
      </RadioGroup>
      <p class="text-xs text-muted-foreground">{{ t("language.note") }}</p>
    </SectionCard>
  </PageShell>
</template>
