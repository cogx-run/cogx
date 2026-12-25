<script setup lang="ts">
// 全局管理 → 工作区登记表单：选择目录、填写名称与随启动选项，提交交给页面执行。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";
import { Label } from "@src/components/ui/label";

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
  <div class="flex flex-wrap items-center gap-2 border-t border-border pt-4">
    <input
      ref="chooseButton"
      class="h-9 min-w-64 flex-1 rounded-md border border-input bg-background px-3 text-sm text-foreground placeholder:text-muted-foreground outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
      readonly
      :placeholder="t('globalWorkspaces.pathPlaceholder')"
      :value="pathValue"
    />
    <Button variant="outline" :disabled="picking" @click="emit('choose-dir')">
      {{ picking ? t("globalWorkspaces.choosing") : t("globalWorkspaces.chooseDir") }}
    </Button>
    <Input
      class="w-44"
      :placeholder="t('globalWorkspaces.namePlaceholder')"
      :model-value="nameValue"
      @update:model-value="emit('update-name', String($event))"
    />
    <div class="flex items-center gap-2">
      <Checkbox
        id="cogx-register-startup"
        :model-value="openOnStartup"
        @update:model-value="emit('update-open-on-startup', $event === true)"
      />
      <Label
        for="cogx-register-startup"
        class="cursor-pointer text-sm font-normal text-muted-foreground"
      >
        {{ t("globalWorkspaces.openOnStartup") }}
      </Label>
    </div>
    <Button @click="emit('register')">{{ t("globalWorkspaces.registerAction") }}</Button>
  </div>
</template>
