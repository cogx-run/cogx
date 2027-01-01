<script setup lang="ts">
// 单行快捷键绑定：事件多选 + 组合键录制按钮 + 删除按钮，全局与应用内两组共用。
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
  recording: boolean;
  conflictReason: string | null;
}>();

const emit = defineEmits<{
  "update:binding": [value: ShortcutBinding];
  "start-record": [];
  remove: [];
}>();

const { t } = useI18n();

// 事件选择变化时合并回整行绑定，保留组合键与启用状态。
function onEventsChange(events: string[]): void {
  emit("update:binding", { ...props.binding, events });
}

// 切换该行启用状态；停用行不注册系统热键，也不参与应用内匹配。
function onEnabledChange(enabled: boolean): void {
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
        @update:model-value="onEventsChange"
      />
      <Button
        type="button"
        :variant="recording ? 'default' : 'outline'"
        size="sm"
        bem="cogx-shortcut-row__recorder"
        class="h-9 w-52 shrink-0 justify-center px-2 text-xs"
        :class="recording ? 'border-primary bg-primary/10 text-primary' : ''"
        @click="emit('start-record')"
      >
        <span v-if="recording">{{ t("shortcuts.recording") }}</span>
        <span v-else-if="binding.accelerator.length > 0">{{
          formatAccelerator(binding.accelerator)
        }}</span>
        <span v-else class="text-muted-foreground">
          {{ recommended ?? t("shortcuts.recordShortcut") }}
        </span>
      </Button>
      <span class="cogx-shortcut-row__enabled inline-flex shrink-0 items-center gap-1.5 text-xs">
        <Checkbox
          :model-value="binding.enabled"
          :aria-label="t('shortcuts.enabled')"
          @update:model-value="onEnabledChange($event === true)"
        />
        <span
          class="cursor-pointer text-muted-foreground select-none"
          @click="onEnabledChange(!binding.enabled)"
        >
          {{ t("shortcuts.enabled") }}
        </span>
      </span>
      <Button variant="ghost" size="sm" bem="cogx-shortcut-row__remove" @click="emit('remove')">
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
