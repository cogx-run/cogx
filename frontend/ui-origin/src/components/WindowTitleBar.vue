<script setup lang="ts">
// 宿主自绘标题栏：macOS 宿主窗口保留原生红绿灯（Overlay）只画拖拽与标题；
// Windows/Linux 宿主窗口画标题与最小化/最大化/关闭；dialog 只画关闭；compact 画拖拽区与非 macOS 关闭按钮。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import {
  applyPlatformAttribute,
  closeWindow as closeHostWindow,
  detectInitialPlatform,
  fetchWindowState,
  isInteractiveTarget,
  minimizeWindow,
  startWindowDragging,
  toggleWindowMaximize,
} from "@src/ui/window-chrome";

const props = withDefaults(
  defineProps<{
    client: HostClient;
    title: string;
    mode?: "host" | "dialog" | "compact";
  }>(),
  { mode: "host" },
);

const emit = defineEmits<{ close: [] }>();

const initialPlatform = detectInitialPlatform();
const platform = ref<string>(initialPlatform);
applyPlatformAttribute(initialPlatform);
const maximized = ref(false);
let resizeTimer: ReturnType<typeof setTimeout> | null = null;

const isMac = computed(() => platform.value === "macos");
const isHost = computed(() => props.mode === "host");
const isDialog = computed(() => props.mode === "dialog");
const isCompact = computed(() => props.mode === "compact");
// macOS 宿主窗口保留原生红绿灯，不再画自定义窗口按钮；dialog 全平台只画关闭按钮；
// compact（独立程序坞窗口）在 macOS 有原生红绿灯，不重复画关闭按钮。
const showControls = computed(() => isHost.value && platform.value.length > 0 && !isMac.value);
const showClose = computed(() => {
  if (isDialog.value) {
    return true;
  }
  if (isHost.value) {
    return showControls.value;
  }
  return platform.value.length > 0 && !isMac.value;
});
const barClass = computed(() => ({
  "cogx-titlebar--mac": isMac.value,
  "cogx-titlebar--host": isHost.value,
  "cogx-titlebar--dialog": isDialog.value,
  "cogx-titlebar--compact": isCompact.value,
}));

// 读取窗口状态与平台标识，同步到 html[data-platform] 供窗口外壳边框样式使用；dialog 不需要平台信息。
async function refreshState(): Promise<void> {
  if (isDialog.value) {
    return;
  }
  const state = await fetchWindowState(props.client);
  if (state === null) {
    return;
  }
  maximized.value = state.maximized;
  platform.value = state.platform;
  applyPlatformAttribute(state.platform);
}

function handleResize(): void {
  if (!showControls.value) {
    return;
  }
  if (resizeTimer !== null) {
    clearTimeout(resizeTimer);
  }
  resizeTimer = setTimeout(() => {
    resizeTimer = null;
    void refreshState();
  }, 100);
}

// 标题栏空白区域按下左键开始拖动窗口；按钮与标记交互区域不触发拖动。
async function startDragging(event: MouseEvent): Promise<void> {
  if (event.button !== 0 || isInteractiveTarget(event)) {
    return;
  }
  await startWindowDragging(props.client);
}

function minimize(): void {
  void minimizeWindow(props.client);
}

async function toggleMaximize(): Promise<void> {
  const value = await toggleWindowMaximize(props.client);
  if (value !== null) {
    maximized.value = value;
  }
}

// 双击标题栏空白区域切换最大化（仅宿主窗口）。
async function handleDoubleClick(event: MouseEvent): Promise<void> {
  if (!isHost.value || isInteractiveTarget(event)) {
    return;
  }
  await toggleMaximize();
}

async function closeWindow(): Promise<void> {
  if (props.mode === "dialog") {
    emit("close");
    return;
  }
  await closeHostWindow(props.client);
}

onMounted(() => {
  if (isDialog.value) {
    return;
  }
  void refreshState();
  window.addEventListener("resize", handleResize);
});

onBeforeUnmount(() => {
  window.removeEventListener("resize", handleResize);
  if (resizeTimer !== null) {
    clearTimeout(resizeTimer);
    resizeTimer = null;
  }
});
</script>

<template>
  <header
    class="cogx-titlebar"
    :class="barClass"
    @mousedown="startDragging"
    @dblclick="handleDoubleClick"
  >
    <div class="cogx-titlebar__drag">
      <slot name="leading" />
      <span v-if="mode !== 'compact'" class="cogx-titlebar__title">{{ title }}</span>
    </div>
    <div v-if="showClose" class="cogx-titlebar__controls">
      <button
        v-if="showControls"
        type="button"
        class="cogx-titlebar__btn"
        aria-label="minimize"
        @click="minimize"
      >
        <svg
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <path d="M3 8h10" />
        </svg>
      </button>
      <button
        v-if="showControls"
        type="button"
        class="cogx-titlebar__btn"
        :aria-label="maximized ? 'restore' : 'maximize'"
        @click="toggleMaximize"
      >
        <svg
          v-if="maximized"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <rect x="5" y="3" width="8" height="8" />
          <path d="M3 5v8h8" />
        </svg>
        <svg
          v-else
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <rect x="3.5" y="3.5" width="9" height="9" />
        </svg>
      </button>
      <button
        type="button"
        class="cogx-titlebar__btn cogx-titlebar__btn--close"
        aria-label="close"
        @click="closeWindow"
      >
        <svg
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <path d="M4 4l8 8M12 4l-8 8" />
        </svg>
      </button>
    </div>
  </header>
</template>
