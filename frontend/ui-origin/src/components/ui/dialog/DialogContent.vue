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
    }
  >(),
  {
    showCloseButton: true,
  },
);
const emits = defineEmits<DialogContentEmits>();

const delegatedProps = reactiveOmit(props, "class", "bem", "showCloseButton");

const forwarded = useForwardPropsEmits(delegatedProps, emits);

// 点击遮罩或外部区域时阻止关闭，避免误触丢失输入或进度；弹窗由内部按钮或 Esc 关闭。
function onInteractOutside(event: Event): void {
  event.preventDefault();
}
</script>

<template>
  <DialogPortal>
    <DialogOverlay />
    <DialogContent
      data-slot="dialog-content"
      v-bind="{ ...$attrs, ...forwarded }"
      :disable-outside-pointer-events="false"
      :class="cn(props.bem, DIALOG_CONTENT_CLASS, props.class)"
      @interact-outside="onInteractOutside"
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
