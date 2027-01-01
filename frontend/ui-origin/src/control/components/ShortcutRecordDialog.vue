<script setup lang="ts">
// 快捷键录制弹窗：页面内独立模态窗，按下组合键实时预览，点击保存立即写入当前行并生效，支持清除与 Esc 取消。
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { acceleratorFromEvent, formatAccelerator, isMacPlatform } from "@cogx/shared/accelerator";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";

const props = defineProps<{
  open: boolean;
  scopeLabel: string;
  current: string;
  eventLabels: string[];
  saving: boolean;
}>();

const emit = defineEmits<{
  cancel: [];
  save: [accelerator: string];
  clear: [];
}>();

const { t } = useI18n();
// 弹窗内已按下的组合键（规范文本）；null 表示本次尚未按下有效组合键。
const pending = ref<string | null>(null);

// 展示用组合键：优先显示本次按下的，尚未按下时显示当前绑定。
const displayText = computed(() => {
  if (pending.value !== null) {
    return formatAccelerator(pending.value, isMacPlatform());
  }
  if (props.current.length > 0) {
    return formatAccelerator(props.current, isMacPlatform());
  }
  return "";
});

// 当前绑定文本，用于提示“按新组合键替换”。
const currentText = computed(() => formatAccelerator(props.current, isMacPlatform()));

// 把格式化后的组合键拆成按键片段，用按键样式逐个展示并自动换行，避免长组合键溢出。
const displayTokens = computed<string[]>(() => {
  if (displayText.value.length === 0) {
    return [];
  }
  return displayText.value
    .split("+")
    .map((token) => token.trim())
    .filter((token) => token.length > 0);
});

// 当前行所绑定事件的摘要文本，过长时由界面截断。
const eventsText = computed(() => props.eventLabels.join(t("common.listSeparator")));

// 弹窗开启期间在捕获阶段监听键盘：Esc 取消、Backspace/Delete 重置输入、其余有效组合键写入预览。
function handleKeydown(event: KeyboardEvent): void {
  if (!props.open || props.saving) {
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    emit("cancel");
    return;
  }
  if (event.key === "Backspace" || event.key === "Delete") {
    event.preventDefault();
    event.stopPropagation();
    pending.value = null;
    return;
  }
  const accelerator = acceleratorFromEvent(event, isMacPlatform());
  if (accelerator === null) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  pending.value = accelerator;
}

function stopListening(): void {
  window.removeEventListener("keydown", handleKeydown, true);
}

// 打开时清空上次输入并开始监听键盘，关闭时移除监听。
watch(
  () => props.open,
  (open) => {
    if (open) {
      pending.value = null;
      window.addEventListener("keydown", handleKeydown, true);
      return;
    }
    stopListening();
  },
  { immediate: true },
);

onBeforeUnmount(stopListening);

function onSave(): void {
  if (pending.value !== null) {
    emit("save", pending.value);
  }
}
</script>

<template>
  <Dialog
    :open="open"
    @update:open="
      (value: boolean) => {
        if (!value) {
          emit('cancel');
        }
      }
    "
  >
    <DialogContent bem="cogx-shortcut-record-dialog" class="sm:max-w-md">
      <DialogHeader>
        <DialogTitle>{{ t("shortcuts.recordDialogTitle") }}</DialogTitle>
        <DialogDescription>{{ t("shortcuts.recordDialogDesc") }}</DialogDescription>
      </DialogHeader>
      <div
        class="cogx-shortcut-record-dialog__meta flex min-w-0 flex-col gap-1 text-xs text-muted-foreground"
      >
        <p class="cogx-shortcut-record-dialog__scope truncate">{{ scopeLabel }}</p>
        <p
          v-if="eventLabels.length > 0"
          class="cogx-shortcut-record-dialog__events truncate"
          :title="eventsText"
        >
          {{ t("shortcuts.recordDialogEvents", { events: eventsText }) }}
        </p>
      </div>
      <div
        class="cogx-shortcut-record-dialog__stage flex min-h-28 flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border p-4 text-center"
        :class="{
          'cogx-shortcut-record-dialog__stage--pressed border-primary bg-primary/5':
            pending !== null,
        }"
      >
        <div
          v-if="displayTokens.length > 0"
          class="cogx-shortcut-record-dialog__keys flex flex-wrap items-center justify-center gap-1.5"
        >
          <template v-for="(token, index) in displayTokens" :key="`${token}-${index}`">
            <span
              v-if="index > 0"
              class="cogx-shortcut-record-dialog__plus text-muted-foreground"
              aria-hidden="true"
            >
              +
            </span>
            <kbd
              class="cogx-shortcut-record-dialog__key rounded-md border border-border bg-background px-2.5 py-1 font-mono text-sm font-medium text-foreground shadow-xs"
            >
              {{ token }}
            </kbd>
          </template>
        </div>
        <p v-else class="cogx-shortcut-record-dialog__prompt text-sm text-muted-foreground">
          {{ t("shortcuts.recordDialogPrompt") }}
        </p>
        <p
          v-if="pending === null && current.length > 0"
          class="cogx-shortcut-record-dialog__current text-[11px] text-muted-foreground"
        >
          {{ t("shortcuts.recordDialogCurrent", { keys: currentText }) }}
        </p>
      </div>
      <p class="cogx-shortcut-record-dialog__hint text-xs text-muted-foreground">
        {{ t("shortcuts.recordDialogHint") }}
      </p>
      <DialogFooter class="gap-2">
        <Button
          variant="ghost"
          bem="cogx-shortcut-record-dialog__clear-button"
          class="sm:mr-auto"
          :disabled="current.length === 0 || saving"
          @click="emit('clear')"
        >
          {{ t("shortcuts.recordDialogClear") }}
        </Button>
        <Button
          variant="outline"
          bem="cogx-shortcut-record-dialog__cancel-button"
          :disabled="saving"
          @click="emit('cancel')"
        >
          {{ t("common.cancel") }}
        </Button>
        <Button
          bem="cogx-shortcut-record-dialog__confirm-button"
          :loading="saving"
          :disabled="pending === null || saving"
          @click="onSave"
        >
          {{ t("shortcuts.save") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
