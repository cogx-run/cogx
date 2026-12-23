<script setup lang="ts">
// 全局管理 → 界面语言：只提供具体语言选项，切换后立即同步窗口、托盘与插件。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import { errorMessage } from "@cogx/host-api/error";
import { switchLanguage } from "@src/i18n/host-language";
import { useControlStore } from "@src/control/context";
import { LANGUAGE_NAMES, SUPPORTED_LANGUAGES, currentLanguage } from "@src/i18n";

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
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("language.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("language.desc") }}</p>
    <p class="text-xs font-medium text-slate-700">
      {{ t("language.current", { language: LANGUAGE_NAMES[current] }) }}
    </p>
    <p v-if="notice !== null" class="text-xs text-sky-600">{{ notice }}</p>
    <div class="flex flex-col gap-2">
      <label
        v-for="language in SUPPORTED_LANGUAGES"
        :key="language"
        class="flex items-center gap-2 text-xs text-slate-800"
      >
        <input
          type="radio"
          name="cogx-language"
          :value="language"
          :checked="current === language"
          :disabled="switching"
          @change="choose(language)"
        />
        <span class="font-medium">{{ LANGUAGE_NAMES[language] }}</span>
      </label>
    </div>
    <p class="text-[11px] text-slate-500">{{ t("language.note") }}</p>
  </section>
</template>
