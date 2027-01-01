<script setup lang="ts">
import type { DialogRootEmits, DialogRootProps } from "reka-ui";
import { reactiveOmit } from "@vueuse/core";
import { DialogRoot, useForwardPropsEmits } from "reka-ui";

const props = defineProps<DialogRootProps>();
const emits = defineEmits<DialogRootEmits>();

// 内置弹窗统一走非模态层：modal 模式会锁 body pointer-events、隐藏其它元素并困住焦点，
// 导致标题栏与弹窗自身无法点击。这里始终禁用 modal，遮罩只负责视觉遮挡与拦截页面内容。
const delegatedProps = reactiveOmit(props, "modal");
const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <DialogRoot v-slot="slotProps" data-slot="dialog" v-bind="forwarded" :modal="false">
    <slot v-bind="slotProps" />
  </DialogRoot>
</template>
