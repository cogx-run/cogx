// 全局轻提示状态：统一由 ToastHost 渲染在窗口左下角，避免页面内联提示造成布局抖动。

import { ref } from "vue";

export type ToastVariant = "info" | "success" | "error";

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastItem {
  id: number;
  message: string;
  variant: ToastVariant;
  action: ToastAction | null;
}

const TOAST_DURATION_MS = 3200;
const MAX_TOASTS = 3;

export const toasts = ref<ToastItem[]>([]);
const timers = new Map<number, number>();
let sequence = 0;

// 移除指定提示并清理定时器。
export function dismissToast(id: number): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    window.clearTimeout(timer);
    timers.delete(id);
  }
  toasts.value = toasts.value.filter((item) => item.id !== id);
}

// 显示一条轻提示；相同文案重复触发时先清掉旧提示，避免堆叠。
export function showToast(
  message: string,
  variant: ToastVariant = "info",
  action: ToastAction | null = null,
): number {
  const trimmed = message.trim();
  if (trimmed.length === 0) {
    return 0;
  }
  for (const item of toasts.value) {
    if (item.message === trimmed) {
      dismissToast(item.id);
    }
  }
  sequence += 1;
  const id = sequence;
  const next = [...toasts.value, { id, message: trimmed, variant, action }];
  toasts.value = next.slice(Math.max(0, next.length - MAX_TOASTS));
  timers.set(
    id,
    window.setTimeout(() => dismissToast(id), TOAST_DURATION_MS),
  );
  return id;
}
