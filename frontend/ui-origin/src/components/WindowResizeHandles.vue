<script setup lang="ts">
// 无边框独立窗口的八方向缩放热区：贴合窗口可见边框，悬停显示缩放光标并交给宿主开始缩放。

import type { WindowStartResizeDraggingParams } from "@cogx/shared/types/WindowStartResizeDraggingParams";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";

type ResizeDirection = WindowStartResizeDraggingParams["direction"];

const props = defineProps<{ client: HostClient }>();
const emit = defineEmits<{ error: [message: string] }>();

const handles: Array<{ direction: ResizeDirection; className: string }> = [
  { direction: "north", className: "window-resize-n" },
  { direction: "south", className: "window-resize-s" },
  { direction: "east", className: "window-resize-e" },
  { direction: "west", className: "window-resize-w" },
  { direction: "north_east", className: "window-resize-ne" },
  { direction: "north_west", className: "window-resize-nw" },
  { direction: "south_east", className: "window-resize-se" },
  { direction: "south_west", className: "window-resize-sw" },
];

// 把方向交给宿主窗口层调用 start_resize_dragging。
function startResize(direction: ResizeDirection): void {
  void props.client.api.window.start_resize_dragging({ direction }).catch((error: unknown) => {
    emit("error", errorMessage(error));
  });
}
</script>

<template>
  <div class="window-resize-layer">
    <div
      v-for="handle in handles"
      :key="handle.direction"
      class="window-resize-handle"
      :class="handle.className"
      @pointerdown.prevent.stop="startResize(handle.direction)"
    />
  </div>
</template>

<style scoped>
.window-resize-layer {
  position: absolute;
  inset: 0;
  z-index: 150;
  pointer-events: none;
}

.window-resize-handle {
  position: absolute;
  pointer-events: auto;
}

.window-resize-n {
  top: 0;
  left: 10px;
  right: 10px;
  height: 6px;
  cursor: ns-resize;
}

.window-resize-s {
  bottom: 0;
  left: 10px;
  right: 10px;
  height: 6px;
  cursor: ns-resize;
}

.window-resize-e {
  top: 10px;
  right: 0;
  bottom: 10px;
  width: 6px;
  cursor: ew-resize;
}

.window-resize-w {
  top: 10px;
  left: 0;
  bottom: 10px;
  width: 6px;
  cursor: ew-resize;
}

.window-resize-ne {
  top: 0;
  right: 0;
  width: 10px;
  height: 10px;
  cursor: nesw-resize;
}

.window-resize-nw {
  top: 0;
  left: 0;
  width: 10px;
  height: 10px;
  cursor: nwse-resize;
}

.window-resize-se {
  right: 0;
  bottom: 0;
  width: 10px;
  height: 10px;
  cursor: nwse-resize;
}

.window-resize-sw {
  bottom: 0;
  left: 0;
  width: 10px;
  height: 10px;
  cursor: nesw-resize;
}
</style>
