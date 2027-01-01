<script setup lang="ts">
// 全局管理 → 工作区登记表单：选择或手动输入目录，校验通过后才允许登记并打开。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";

const props = defineProps<{
  pathValue: string;
  picking: boolean;
  checking: boolean;
  valid: boolean;
  invalidReason: string | null;
  busy?: boolean;
  pulseChoose?: boolean;
}>();

const emit = defineEmits<{
  "update-path": [value: string];
  "choose-dir": [];
  register: [];
}>();

const { t } = useI18n();
const pathInput = ref<HTMLInputElement | null>(null);

const hintText = computed(() => {
  if (props.checking) {
    return t("globalWorkspaces.checking");
  }
  if (props.pathValue.trim().length === 0) {
    return t("globalWorkspaces.pathPlaceholder");
  }
  if (props.valid) {
    return t("globalWorkspaces.pathValid");
  }
  if (props.invalidReason === "duplicate") {
    return t("globalWorkspaces.pathDuplicate");
  }
  if (props.invalidReason === "not_directory") {
    return t("globalWorkspaces.pathNotDirectory");
  }
  if (props.invalidReason === "dot_directory") {
    return t("globalWorkspaces.pathDotDir");
  }
  if (props.invalidReason === "not_found") {
    return t("globalWorkspaces.pathNotFound");
  }
  return "";
});

// 供父页面定位到目录输入框，便于从快捷入口跳到登记表单。
function focusChoose(): void {
  pathInput.value?.focus();
}

defineExpose({ focusChoose });
</script>

<template>
  <div class="cogx-workspace-register-form flex flex-col gap-2">
    <div class="cogx-workspace-register-form__field-row flex flex-wrap items-center gap-2">
      <Input
        ref="pathInput"
        class="h-9 min-w-64 flex-1"
        :placeholder="t('globalWorkspaces.pathPlaceholder')"
        :model-value="pathValue"
        :disabled="busy"
        @update:model-value="emit('update-path', String($event))"
      />
      <Button
        :bem="
          props.pulseChoose
            ? 'cogx-workspace-register-form__choose-button cogx-workspace-register-form__choose-button--pulse'
            : 'cogx-workspace-register-form__choose-button'
        "
        variant="outline"
        :loading="picking"
        :disabled="busy"
        @click="emit('choose-dir')"
      >
        {{ t("globalWorkspaces.chooseDir") }}
      </Button>
      <Button
        bem="cogx-workspace-register-form__register-button"
        :loading="busy"
        :disabled="!valid || checking"
        @click="emit('register')"
      >
        {{ t("globalWorkspaces.registerAction") }}
      </Button>
    </div>
    <p
      class="cogx-workspace-register-form__hint text-xs"
      :class="valid && !checking ? 'text-muted-foreground' : 'text-destructive'"
    >
      {{ hintText }}
    </p>
  </div>
</template>
