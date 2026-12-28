<script setup lang="ts">
// 宿主自绘标题栏：macOS 宿主窗口保留原生红绿灯（Overlay）只画拖拽与标题；
// Windows/Linux 宿主窗口画标题与最小化/最大化/关闭；dialog 只画关闭；compact 画拖拽区与非 macOS 关闭按钮。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import WindowControlButtons from "@src/components/WindowControlButtons.vue";
import {
  applyPlatformAttribute,
  detectInitialPlatform,
  fetchWindowState,
  isInteractiveTarget,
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
// compact（独立插件坞窗口）在 macOS 有原生红绿灯，不重复画关闭按钮。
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

// 双击标题栏空白区域切换最大化（仅宿主窗口）。
async function handleDoubleClick(event: MouseEvent): Promise<void> {
  if (!isHost.value || isInteractiveTarget(event)) {
    return;
  }
  const value = await toggleWindowMaximize(props.client);
  if (value !== null) {
    maximized.value = value;
  }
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
    data-cogx-titlebar
    :class="barClass"
    @mousedown="startDragging"
    @dblclick="handleDoubleClick"
  >
    <div class="cogx-titlebar__drag" data-cogx-titlebar-drag>
      <slot name="leading" />
      <span v-if="mode !== 'compact'" class="cogx-titlebar__title" data-cogx-titlebar-title>{{
        title
      }}</span>
    </div>
    <WindowControlButtons
      v-if="showClose"
      :client="client"
      :maximized="maximized"
      :show-window-buttons="showControls"
      :close-mode="isDialog ? 'emit' : 'window'"
      @maximize="(value: boolean) => (maximized = value)"
      @close="emit('close')"
    />
  </header>
</template>
