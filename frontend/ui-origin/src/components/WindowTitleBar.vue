<script setup lang="ts">
// 宿主自绘标题栏：macOS 宿主窗口保留原生红绿灯（Overlay）只画拖拽与标题；
// Windows/Linux 宿主窗口画标题与最小化/最大化/关闭；dialog 只画关闭；compact 只画关闭与拖拽区。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";

const props = withDefaults(
  defineProps<{
    client: HostClient;
    title: string;
    mode?: "host" | "dialog" | "compact";
  }>(),
  { mode: "host" },
);

const emit = defineEmits<{ close: [] }>();

const platform = ref<string>("");
const maximized = ref(false);
let resizeTimer: ReturnType<typeof setTimeout> | null = null;

const isMac = computed(() => platform.value === "macos");
// macOS 宿主窗口保留原生红绿灯，不再画自定义窗口按钮；dialog/compact 全平台都需自绘关闭按钮。
const showControls = computed(
  () => props.mode === "host" && platform.value.length > 0 && !isMac.value,
);
const showMinMax = computed(() => props.mode === "host");
const showClose = computed(() => props.mode !== "host" || showControls.value);
const barClass = computed(() => ({
  "cogx-titlebar--mac": isMac.value,
  "cogx-titlebar--host": props.mode === "host",
  "cogx-titlebar--dialog": props.mode === "dialog",
  "cogx-titlebar--compact": props.mode === "compact",
}));

// 读取窗口状态与平台标识，同步到 html[data-platform] 供窗口外壳边框样式使用。
async function refreshState(): Promise<void> {
  try {
    const state = await props.client.api.window.state();
    maximized.value = state.maximized;
    platform.value = state.platform;
    document.documentElement.dataset.platform = state.platform;
  } catch {
    // 状态读取失败时保持默认布局，不阻塞页面。
  }
}

function handleResize(): void {
  if (!showMinMax.value) {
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

// 标题栏空白区域按下左键开始拖动窗口；按钮区域不触发拖动。
async function startDragging(event: MouseEvent): Promise<void> {
  if (event.button !== 0) {
    return;
  }
  const target = event.target as HTMLElement | null;
  if (target !== null && target.closest("button") !== null) {
    return;
  }
  try {
    await props.client.api.window.start_dragging();
  } catch {
    // 拖动失败忽略，不影响页面操作。
  }
}

async function minimize(): Promise<void> {
  try {
    await props.client.api.window.minimize();
  } catch {
    // 最小化失败忽略。
  }
}

async function toggleMaximize(): Promise<void> {
  try {
    const state = await props.client.api.window.toggle_maximize();
    maximized.value = state.maximized;
  } catch {
    // 最大化切换失败忽略。
  }
}

// 双击标题栏空白区域切换最大化（仅宿主窗口）。
async function handleDoubleClick(event: MouseEvent): Promise<void> {
  if (!showMinMax.value) {
    return;
  }
  const target = event.target as HTMLElement | null;
  if (target !== null && target.closest("button") !== null) {
    return;
  }
  await toggleMaximize();
}

async function closeWindow(): Promise<void> {
  if (props.mode === "dialog") {
    emit("close");
    return;
  }
  try {
    await props.client.api.window.close();
  } catch {
    // 关闭失败忽略。
  }
}

onMounted(() => {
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
      <span v-if="mode !== 'compact'" class="cogx-titlebar__title">{{ title }}</span>
    </div>
    <div v-if="showClose" class="cogx-titlebar__controls">
      <button
        v-if="showControls && showMinMax"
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
        v-if="showControls && showMinMax"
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
        v-if="showClose"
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
