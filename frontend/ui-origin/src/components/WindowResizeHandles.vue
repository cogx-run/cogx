<script setup lang="ts">
// 无边框独立窗口的八方向缩放热区：贴合窗口可见边框，悬停显示缩放光标并交给宿主开始缩放。

import type { WindowStartResizeDraggingParams } from "@cogx/shared/types/WindowStartResizeDraggingParams";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";

type ResizeDirection = WindowStartResizeDraggingParams["direction"];

const props = defineProps<{ client: HostClient }>();
const emit = defineEmits<{ error: [message: string] }>();

const handles: Array<{ direction: ResizeDirection; className: string }> = [
  { direction: "north", className: "cogx-window-resize-handles__handle--north" },
  { direction: "south", className: "cogx-window-resize-handles__handle--south" },
  { direction: "east", className: "cogx-window-resize-handles__handle--east" },
  { direction: "west", className: "cogx-window-resize-handles__handle--west" },
  { direction: "north_east", className: "cogx-window-resize-handles__handle--north-east" },
  { direction: "north_west", className: "cogx-window-resize-handles__handle--north-west" },
  { direction: "south_east", className: "cogx-window-resize-handles__handle--south-east" },
  { direction: "south_west", className: "cogx-window-resize-handles__handle--south-west" },
];

// 把方向交给宿主窗口层调用 start_resize_dragging。
function startResize(direction: ResizeDirection): void {
  void props.client.api.window.start_resize_dragging({ direction }).catch((error: unknown) => {
    emit("error", errorMessage(error));
  });
}
</script>

<template>
  <div class="cogx-window-resize-handles" data-cogx-resize-handles>
    <div
      v-for="handle in handles"
      :key="handle.direction"
      class="cogx-window-resize-handles__handle"
      :class="handle.className"
      @pointerdown.prevent.stop="startResize(handle.direction)"
    />
  </div>
</template>
