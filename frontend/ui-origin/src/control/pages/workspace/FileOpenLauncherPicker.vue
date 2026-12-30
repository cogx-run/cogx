<script setup lang="ts">
// 单后缀打开方式多选下拉框：列出能打开该后缀的启动器，已选中的始终保留展示。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { launcherOpensExtension } from "@src/ui/file-open";
import { Button } from "@src/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";

const props = defineProps<{
  launchers: LauncherView[];
  extension: string;
  modelValue: string[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: string[]];
}>();

const { t } = useI18n();

const options = computed<LauncherView[]>(() => {
  const result: LauncherView[] = [];
  for (const launcher of props.launchers) {
    if (
      launcherOpensExtension(launcher, props.extension) ||
      props.modelValue.includes(launcher.launcher_id)
    ) {
      result.push(launcher);
    }
  }
  return result;
});

const summary = computed(() => {
  if (props.modelValue.length === 0) {
    return t("workspaceFiles.openersNone");
  }
  const names: string[] = [];
  for (const id of props.modelValue) {
    const found = props.launchers.find((item) => item.launcher_id === id);
    names.push(found !== undefined ? found.name : id);
  }
  return names.join(" · ");
});

function toggle(launcherId: string): void {
  if (props.modelValue.includes(launcherId)) {
    emit(
      "update:modelValue",
      props.modelValue.filter((item) => item !== launcherId),
    );
    return;
  }
  emit("update:modelValue", [...props.modelValue, launcherId]);
}
</script>

<template>
  <div class="cogx-file-open-launcher-picker flex flex-col items-end gap-1">
    <DropdownMenu>
      <DropdownMenuTrigger as-child>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-file-open-launcher-picker__trigger"
          class="w-56 justify-between"
          :disabled="disabled === true"
        >
          <span class="truncate">{{ summary }}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" class="max-h-72 min-w-56 overflow-y-auto">
        <DropdownMenuItem
          v-for="launcher in options"
          :key="launcher.launcher_id"
          @select.prevent="toggle(launcher.launcher_id)"
        >
          <span class="w-4 text-center text-xs">
            {{ modelValue.includes(launcher.launcher_id) ? "✓" : "" }}
          </span>
          <span class="truncate">{{ launcher.name }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="options.length === 0" disabled>
          {{ t("workspaceFiles.openersEmpty") }}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  </div>
</template>
