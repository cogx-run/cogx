<script setup lang="ts">
// 统一二次确认弹窗：基于 shadcn-vue AlertDialog，替代浏览器原生 confirm。
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@src/components/ui/alert-dialog";
import { Button } from "@src/components/ui/button";

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    description: string;
    confirmText?: string;
    cancelText?: string;
    destructive?: boolean;
  }>(),
  {
    destructive: false,
  },
);

const emit = defineEmits<{
  "update:open": [value: boolean];
  confirm: [];
}>();

function onOpenChange(value: boolean): void {
  emit("update:open", value);
}

function onConfirm(): void {
  emit("confirm");
  emit("update:open", false);
}
</script>

<template>
  <AlertDialog :open="props.open" @update:open="onOpenChange">
    <AlertDialogContent bem="cogx-confirm-dialog">
      <AlertDialogHeader>
        <AlertDialogTitle>{{ props.title }}</AlertDialogTitle>
        <AlertDialogDescription>{{ props.description }}</AlertDialogDescription>
      </AlertDialogHeader>
      <AlertDialogFooter>
        <AlertDialogCancel>{{ props.cancelText }}</AlertDialogCancel>
        <!--
          不能直接用 AlertDialogAction：它内部是 DialogClose，会在点击时先触发 update:open(false)，
          父组件随即清空待确认对象，业务确认回调只能读到空值导致删除/移除无效。
        -->
        <Button
          :variant="props.destructive ? 'destructive' : 'default'"
          bem="cogx-confirm-dialog__confirm-button"
          @click="onConfirm"
        >
          {{ props.confirmText }}
        </Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
