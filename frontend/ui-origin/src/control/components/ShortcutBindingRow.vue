<script setup lang="ts">
// 单行快捷键绑定：事件多选 + 组合键录制按钮 + 启用勾选框 + 删除按钮，全局与应用内两组共用。
import { computed } from "vue";
import type { ShortcutBinding } from "@cogx/shared/types/ShortcutBinding";
import type { ShortcutEventView } from "@cogx/shared/types/ShortcutEventView";
import { formatAccelerator } from "@cogx/shared/accelerator";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { useI18n } from "vue-i18n";
import ShortcutEventPicker from "@src/control/components/ShortcutEventPicker.vue";

const props = defineProps<{
  events: ShortcutEventView[];
  binding: ShortcutBinding;
  recommended: string | null;
  conflictReason: string | null;
  disabled?: boolean;
}>();

const emit = defineEmits<{
  "update:binding": [value: ShortcutBinding];
  "open-recorder": [];
  remove: [];
}>();

const { t } = useI18n();

// 录制按钮显示文本：已绑定显示组合键，未绑定显示推荐值占位或录制提示。
const recorderText = computed(() => {
  if (props.binding.accelerator.length > 0) {
    return formatAccelerator(props.binding.accelerator);
  }
  return props.recommended ?? t("shortcuts.recordShortcut");
});

// 事件选择变化时合并回整行绑定，保留组合键与启用状态。
function onEventsChange(events: string[]): void {
  if (props.disabled) {
    return;
  }
  emit("update:binding", { ...props.binding, events });
}

// 切换该行启用状态；停用行不注册系统热键，也不参与应用内匹配。
function onEnabledChange(enabled: boolean): void {
  if (props.disabled) {
    return;
  }
  emit("update:binding", { ...props.binding, enabled });
}
</script>

<template>
  <div class="cogx-shortcut-row flex flex-col gap-1.5" :class="binding.enabled ? '' : 'opacity-60'">
    <div class="flex items-center gap-2">
      <ShortcutEventPicker
        :events="events"
        :model-value="binding.events"
        :placeholder="t('shortcuts.selectEvents')"
        :disabled="disabled"
        @update:model-value="onEventsChange"
      />
      <Button
        type="button"
        variant="outline"
        size="sm"
        bem="cogx-shortcut-row__recorder"
        class="h-9 w-52 min-w-0 shrink-0 justify-center overflow-hidden px-2 text-xs"
        :title="recorderText"
        :aria-label="t('shortcuts.recordShortcut')"
        :disabled="disabled"
        @click="emit('open-recorder')"
      >
        <span
          class="cogx-shortcut-row__recorder-text min-w-0 truncate"
          :class="binding.accelerator.length > 0 ? '' : 'text-muted-foreground'"
        >
          {{ recorderText }}
        </span>
      </Button>
      <span class="cogx-shortcut-row__enabled inline-flex shrink-0 items-center gap-1.5 text-xs">
        <Checkbox
          :model-value="binding.enabled"
          :aria-label="t('shortcuts.enabled')"
          :disabled="disabled"
          @update:model-value="onEnabledChange($event === true)"
        />
        <span
          class="cursor-pointer text-muted-foreground select-none"
          @click="onEnabledChange(!binding.enabled)"
        >
          {{ t("shortcuts.enabled") }}
        </span>
      </span>
      <Button
        variant="ghost"
        size="sm"
        bem="cogx-shortcut-row__remove"
        :disabled="disabled"
        @click="emit('remove')"
      >
        {{ t("shortcuts.removeRow") }}
      </Button>
    </div>
    <p
      v-if="binding.accelerator.length > 0 && conflictReason !== null"
      class="text-[11px] text-destructive"
    >
      {{ t(`shortcuts.conflict_${conflictReason}`, t("shortcuts.conflict_occupied")) }}
    </p>
  </div>
</template>
