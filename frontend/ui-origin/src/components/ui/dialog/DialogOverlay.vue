<script setup lang="ts">
import type { HTMLAttributes } from "vue";
import { computed } from "vue";
import { cn } from "cn";
import { injectDialogRootContext, Presence } from "reka-ui";
import { DIALOG_OVERLAY_CLASS } from "./styles";

const props = defineProps<{ class?: HTMLAttributes["class"] }>();
const root = injectDialogRootContext();
const open = computed(() => root.open.value);

// 遮罩自绘而不复用 reka 的 DialogOverlay：后者只在 modal 模式下渲染。
// 遮罩样式层级低于标题栏，点击只阻止页面内容，不会关闭弹窗。
</script>

<template>
  <Presence :present="open">
    <div
      data-slot="dialog-overlay"
      :data-state="open ? 'open' : 'closed'"
      aria-hidden="true"
      :class="cn(DIALOG_OVERLAY_CLASS, props.class)"
      @pointerdown.left.self.prevent
    ></div>
  </Presence>
</template>
