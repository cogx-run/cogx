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
const MAX_TOASTS = 5;

export const toasts = ref<ToastItem[]>([]);
const timers = new Map<number, ReturnType<typeof setTimeout>>();
let sequence = 0;

// 清理单个提示的定时器；用于主动关闭或超出上限被淘汰的提示。
function clearTimer(id: number): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    globalThis.clearTimeout(timer);
    timers.delete(id);
  }
}

// 移除指定提示并清理定时器。
export function dismissToast(id: number): void {
  clearTimer(id);
  toasts.value = toasts.value.filter((item) => item.id !== id);
}

// 显示一条普通提示：空值或空白直接忽略，其余走全局轻提示；替代旧的只写 notice ref。
export function setNotice(message: string | null): void {
  if (message !== null && message.length > 0) {
    showToast(message, "info");
  }
}

// 显示一条轻提示：每次调用都追加独立一条，已有提示内容保持不变，到时间各自消失。
export function showToast(
  message: string,
  variant: ToastVariant = "info",
  action: ToastAction | null = null,
): number {
  const trimmed = message.trim();
  if (trimmed.length === 0) {
    return 0;
  }
  sequence += 1;
  const id = sequence;
  const next = [...toasts.value, { id, message: trimmed, variant, action }];
  while (next.length > MAX_TOASTS) {
    const dropped = next.shift();
    if (dropped !== undefined) {
      clearTimer(dropped.id);
    }
  }
  toasts.value = next;
  timers.set(
    id,
    globalThis.setTimeout(() => dismissToast(id), TOAST_DURATION_MS),
  );
  return id;
}
