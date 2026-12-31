<script setup lang="ts">
// 随工作区主窗启动多选下拉框：选择当前工作区的插件或分屏预设。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { StartupTarget } from "@cogx/shared/types/StartupTarget";
import type { StartupTargetKind } from "@cogx/shared/types/StartupTargetKind";
import { useStartupTargets } from "@src/control/composables/useStartupTargets";
import { Button } from "@src/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";

const props = defineProps<{
  workspaceId: string;
  modelValue: StartupTarget[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: StartupTarget[]];
}>();

const { t } = useI18n();
const { plugins, presets, loading, loadError } = useStartupTargets(() => props.workspaceId);

function targetKey(target: StartupTarget): string {
  return `${target.kind}:${target.target_id}`;
}

const selectedKeys = computed(() => new Set(props.modelValue.map(targetKey)));

const summary = computed(() => {
  if (props.modelValue.length === 0) {
    return t("workspacePrefs.autoStartNone");
  }
  return t("workspacePrefs.autoStartCount", { count: props.modelValue.length });
});

function toggleTarget(kind: StartupTargetKind, targetId: string): void {
  const key = `${kind}:${targetId}`;
  if (selectedKeys.value.has(key)) {
    emit(
      "update:modelValue",
      props.modelValue.filter((item) => targetKey(item) !== key),
    );
    return;
  }
  emit("update:modelValue", [...props.modelValue, { kind, target_id: targetId }]);
}
</script>

<template>
  <div class="cogx-workspace-auto-start-picker flex flex-col items-end gap-1">
    <DropdownMenu>
      <DropdownMenuTrigger as-child>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-workspace-auto-start-picker__trigger"
          class="w-64 justify-between"
          :disabled="disabled === true || loading"
        >
          <span class="truncate">{{ summary }}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" class="max-h-72 min-w-64 overflow-y-auto">
        <DropdownMenuItem
          v-for="plugin in plugins"
          :key="`plugin:${plugin.plugin_id}`"
          @select.prevent="toggleTarget('plugin', plugin.plugin_id)"
        >
          <span class="w-4 text-center text-xs">
            {{ selectedKeys.has(`plugin:${plugin.plugin_id}`) ? "✓" : "" }}
          </span>
          <span class="truncate">{{ plugin.title }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem
          v-for="preset in presets"
          :key="`preset:${preset.preset_id}`"
          @select.prevent="toggleTarget('preset', preset.preset_id)"
        >
          <span class="w-4 text-center text-xs">
            {{ selectedKeys.has(`preset:${preset.preset_id}`) ? "✓" : "" }}
          </span>
          <span class="truncate"> {{ t("wallpaperMode.kindPreset") }} · {{ preset.name }} </span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="plugins.length === 0 && presets.length === 0" disabled>
          {{ t("workspacePrefs.autoStartEmpty") }}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
    <p v-if="loadError !== null" class="text-xs text-destructive">{{ loadError }}</p>
  </div>
</template>
