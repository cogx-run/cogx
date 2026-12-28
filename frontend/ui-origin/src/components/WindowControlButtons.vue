<script setup lang="ts">
// 窗口控制按钮：最小化、最大化/还原与关闭，供两栏外壳与自绘标题栏共用。

import type { HostClient } from "@cogx/ui-api";
import { closeWindow, minimizeWindow, toggleWindowMaximize } from "@src/ui/window-chrome";

const props = withDefaults(
  defineProps<{
    client: HostClient;
    maximized: boolean;
    showWindowButtons?: boolean;
    closeMode?: "window" | "emit";
  }>(),
  { showWindowButtons: true, closeMode: "window" },
);
const emit = defineEmits<{ maximize: [value: boolean]; close: [] }>();

function handleMinimize(): void {
  void minimizeWindow(props.client);
}

async function handleToggleMaximize(): Promise<void> {
  const value = await toggleWindowMaximize(props.client);
  if (value !== null) {
    emit("maximize", value);
  }
}

async function handleClose(): Promise<void> {
  if (props.closeMode === "emit") {
    emit("close");
    return;
  }
  await closeWindow(props.client);
}
</script>

<template>
  <div class="cogx-titlebar__controls" data-cogx-window-controls>
    <button
      v-if="showWindowButtons"
      type="button"
      class="cogx-titlebar__btn cogx-hover"
      data-cogx-window-control="minimize"
      aria-label="minimize"
      @click="handleMinimize"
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
      v-if="showWindowButtons"
      type="button"
      class="cogx-titlebar__btn cogx-hover"
      data-cogx-window-control="maximize"
      :aria-label="maximized ? 'restore' : 'maximize'"
      @click="handleToggleMaximize"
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
      class="cogx-titlebar__btn cogx-titlebar__btn--close cogx-hover"
      data-cogx-window-control="close"
      aria-label="close"
      @click="handleClose"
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
</template>
