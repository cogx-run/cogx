<script setup lang="ts">
import type { AlertDialogContentEmits, AlertDialogContentProps } from "reka-ui";
import type { HTMLAttributes } from "vue";
import { reactiveOmit } from "@vueuse/core";
import { cn } from "cn";
import {
  AlertDialogContent,
  AlertDialogOverlay,
  AlertDialogPortal,
  useForwardPropsEmits,
} from "reka-ui";
import { DIALOG_CONTENT_CLASS, DIALOG_OVERLAY_CLASS } from "../dialog/styles";

defineOptions({
  inheritAttrs: false,
});

const props = defineProps<
  AlertDialogContentProps & { class?: HTMLAttributes["class"]; bem?: HTMLAttributes["class"] }
>();
const emits = defineEmits<AlertDialogContentEmits>();

const delegatedProps = reactiveOmit(props, "class", "bem");

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <AlertDialogPortal>
    <AlertDialogOverlay data-slot="alert-dialog-overlay" :class="DIALOG_OVERLAY_CLASS" />
    <AlertDialogContent
      data-slot="alert-dialog-content"
      v-bind="{ ...$attrs, ...forwarded }"
      :disable-outside-pointer-events="false"
      :class="cn(props.bem, DIALOG_CONTENT_CLASS, props.class)"
    >
      <slot />
    </AlertDialogContent>
  </AlertDialogPortal>
</template>
