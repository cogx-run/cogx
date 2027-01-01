<script setup lang="ts">
import type { DialogContentEmits, DialogContentProps } from "reka-ui";
import type { HTMLAttributes } from "vue";
import { PhX } from "@phosphor-icons/vue";
import { reactiveOmit } from "@vueuse/core";
import { cn } from "cn";
import { DialogClose, DialogContent, DialogPortal, useForwardPropsEmits } from "reka-ui";
import DialogOverlay from "./DialogOverlay.vue";
import { DIALOG_CLOSE_BUTTON_CLASS, DIALOG_CONTENT_CLASS } from "./styles";

defineOptions({
  inheritAttrs: false,
});

const props = withDefaults(
  defineProps<
    DialogContentProps & {
      class?: HTMLAttributes["class"];
      bem?: HTMLAttributes["class"];
      showCloseButton?: boolean;
      closeOnEscape?: boolean;
    }
  >(),
  {
    showCloseButton: true,
    closeOnEscape: true,
  },
);
const emits = defineEmits<DialogContentEmits>();

const delegatedProps = reactiveOmit(
  props,
  "class",
  "bem",
  "showCloseButton",
  "closeOnEscape",
  "disableOutsidePointerEvents",
);

const forwarded = useForwardPropsEmits(delegatedProps, emits);

// 点击遮罩或外部区域时阻止关闭，避免误触丢失输入或进度；弹窗由页内按钮关闭。
function onInteractOutside(event: Event): void {
  event.preventDefault();
}

// 普通弹窗允许 Esc 关闭；引导页等只听页内按钮的弹窗显式关闭 Esc。
function onEscapeKeyDown(event: KeyboardEvent): void {
  if (!props.closeOnEscape) {
    event.preventDefault();
  }
}
</script>

<template>
  <DialogPortal>
    <DialogOverlay />
    <DialogContent
      data-slot="dialog-content"
      v-bind="{ ...$attrs, ...forwarded }"
      :class="cn(props.bem, DIALOG_CONTENT_CLASS, props.class)"
      @interact-outside="onInteractOutside"
      @escape-key-down="onEscapeKeyDown"
    >
      <slot />

      <DialogClose
        v-if="showCloseButton"
        data-slot="dialog-close"
        :class="DIALOG_CLOSE_BUTTON_CLASS"
      >
        <PhX class="size-4" />
        <span class="sr-only">Close</span>
      </DialogClose>
    </DialogContent>
  </DialogPortal>
</template>
