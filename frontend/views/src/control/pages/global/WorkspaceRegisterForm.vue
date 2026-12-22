<script setup lang="ts">
// 全局管理 → 工作区登记表单：选择目录、填写名称与随启动选项，提交交给页面执行。

import { ref } from "vue";
import { useI18n } from "vue-i18n";

defineProps<{
  pathValue: string;
  nameValue: string;
  openOnStartup: boolean;
  picking: boolean;
}>();

const emit = defineEmits<{
  "update-name": [value: string];
  "update-open-on-startup": [value: boolean];
  "choose-dir": [];
  register: [];
}>();

const { t } = useI18n();
const chooseButton = ref<HTMLInputElement | null>(null);

// 供父页面定位到目录输入框，便于从快捷入口跳到登记表单。
function focusChoose(): void {
  chooseButton.value?.focus();
}

defineExpose({ focusChoose });
</script>

<template>
  <div class="flex flex-wrap items-center gap-2 border-t border-slate-200 pt-3">
    <input
      ref="chooseButton"
      class="min-w-64 flex-1 rounded border border-slate-300 bg-slate-50 px-2 py-1 text-xs text-slate-700"
      readonly
      :placeholder="t('globalWorkspaces.pathPlaceholder')"
      :value="pathValue"
    />
    <button
      type="button"
      class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700 disabled:opacity-50"
      :disabled="picking"
      @click="emit('choose-dir')"
    >
      {{ picking ? t("globalWorkspaces.choosing") : t("globalWorkspaces.chooseDir") }}
    </button>
    <input
      class="w-40 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
      :placeholder="t('globalWorkspaces.namePlaceholder')"
      :value="nameValue"
      @input="emit('update-name', ($event.target as HTMLInputElement).value)"
    />
    <label class="flex items-center gap-1.5 text-xs text-slate-600">
      <input
        type="checkbox"
        :checked="openOnStartup"
        @change="emit('update-open-on-startup', ($event.target as HTMLInputElement).checked)"
      />
      {{ t("globalWorkspaces.openOnStartup") }}
    </label>
    <button
      type="button"
      class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
      @click="emit('register')"
    >
      {{ t("globalWorkspaces.registerAction") }}
    </button>
  </div>
</template>
