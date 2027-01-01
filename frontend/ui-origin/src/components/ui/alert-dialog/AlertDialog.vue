<script setup lang="ts">
import type { AlertDialogEmits, AlertDialogProps } from "reka-ui";
import { DialogRoot, useForwardPropsEmits } from "reka-ui";

const props = defineProps<AlertDialogProps>();
const emits = defineEmits<AlertDialogEmits>();

const forwarded = useForwardPropsEmits(props, emits);
</script>

<template>
  <!-- reka 的 AlertDialogRoot 写死 modal=true，会锁住整个文档；这里复用 DialogRoot 的非模态层，保持同样的确认语义。 -->
  <DialogRoot v-slot="slotProps" data-slot="alert-dialog" v-bind="forwarded" :modal="false">
    <slot v-bind="slotProps" />
  </DialogRoot>
</template>
