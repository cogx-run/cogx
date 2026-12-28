<script setup lang="ts">
// 全局轻提示宿主：基于 reka-ui Toast，固定在窗口左下角显示成功/错误/提示消息。

import { PhX } from "@phosphor-icons/vue";
import { ToastClose, ToastProvider, ToastRoot, ToastTitle, ToastViewport } from "reka-ui";
import { Button } from "@src/components/ui/button";
import { dismissToast, toasts } from "@src/control/toast";
</script>

<template>
  <ToastProvider :duration="3200" swipe-direction="right">
    <ToastRoot
      v-for="item in toasts"
      :key="item.id"
      :open="true"
      :duration="3200"
      :type="item.variant === 'error' ? 'foreground' : 'background'"
      class="cogx-toast-host__toast pointer-events-auto flex items-center justify-between gap-3 rounded-lg border border-border bg-card px-3.5 py-2.5 text-sm text-card-foreground shadow-lg"
      :class="item.variant === 'error' ? 'border-destructive/50' : ''"
      @update:open="
        (open: boolean) => {
          if (!open) {
            dismissToast(item.id);
          }
        }
      "
    >
      <ToastTitle class="cogx-toast-host__message min-w-0 break-words">{{
        item.message
      }}</ToastTitle>
      <Button
        v-if="item.action !== null"
        variant="outline"
        size="xs"
        bem="cogx-toast-host__action-button"
        class="shrink-0"
        @click="
          () => {
            item.action?.onClick();
            dismissToast(item.id);
          }
        "
      >
        {{ item.action.label }}
      </Button>
      <ToastClose
        class="cogx-toast-host__close cogx-hover cogx-hover--subtle shrink-0 rounded-md p-1 text-muted-foreground"
        aria-label="Close"
      >
        <PhX class="size-3.5" />
      </ToastClose>
    </ToastRoot>
    <ToastViewport
      class="cogx-toast-host cogx-toast-host__viewport pointer-events-none fixed bottom-4 left-4 z-[200] flex w-auto max-w-sm flex-col gap-2 p-0 outline-none"
    />
  </ToastProvider>
</template>
