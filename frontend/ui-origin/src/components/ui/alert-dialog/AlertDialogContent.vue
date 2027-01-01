<script setup lang="ts">
import type { AlertDialogContentEmits, AlertDialogContentProps } from "reka-ui";
import type { HTMLAttributes } from "vue";
import { reactiveOmit } from "@vueuse/core";
import { cn } from "cn";
import { AlertDialogContent, AlertDialogPortal, useForwardPropsEmits } from "reka-ui";
import DialogOverlay from "../dialog/DialogOverlay.vue";
import { DIALOG_CONTENT_CLASS } from "../dialog/styles";

defineOptions({
  inheritAttrs: false,
});

const props = defineProps<
  AlertDialogContentProps & { class?: HTMLAttributes["class"]; bem?: HTMLAttributes["class"] }
>();
const emits = defineEmits<AlertDialogContentEmits>();

const delegatedProps = reactiveOmit(props, "class", "bem", "disableOutsidePointerEvents");

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <AlertDialogPortal>
    <DialogOverlay />
    <AlertDialogContent
      data-slot="alert-dialog-content"
      v-bind="{ ...$attrs, ...forwarded }"
      :class="cn(props.bem, DIALOG_CONTENT_CLASS, props.class)"
    >
      <slot />
    </AlertDialogContent>
  </AlertDialogPortal>
</template>
