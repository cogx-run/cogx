<script setup lang="ts">
// 插件坞单个入口按钮：统一图标、运行点、激活态与拖拽事件，供右键菜单与普通按钮共用。

import type { DockEntry } from "@src/ui/dock-model";
import { dockEntryIconUrl } from "@src/ui/dock-model";
import PluginAvatar from "@src/components/PluginAvatar.vue";

defineProps<{
  entry: DockEntry;
  column: boolean;
  active: boolean;
  running: boolean;
}>();

const emit = defineEmits<{
  select: [];
  "drag-start": [event: DragEvent];
  drop: [event: DragEvent];
}>();
</script>

<template>
  <button
    type="button"
    draggable="true"
    class="cogx-dock-entry-button"
    :class="[
      'cogx-hover cogx-hover--subtle',
      column
        ? [
            'relative flex size-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border',
            active ? 'border-primary bg-card ring-2 ring-ring/30' : 'border-border bg-muted/40',
          ]
        : ['cogx-workspace-dock__item', active ? 'cogx-workspace-dock__item--active' : ''],
    ]"
    :title="entry.title"
    :data-dock-key="entry.key"
    @click="emit('select')"
    @dragstart="emit('drag-start', $event)"
    @dragover.prevent
    @drop="emit('drop', $event)"
  >
    <PluginAvatar
      :icon-url="dockEntryIconUrl(entry)"
      :title="entry.title"
      :seed="entry.id"
      size="md"
    />
    <span
      v-if="running"
      class="cogx-dock-entry-button__running-dot"
      :class="
        column
          ? 'absolute bottom-1 right-1 size-2 rounded-full bg-primary ring-2 ring-card'
          : 'cogx-workspace-dock__dot'
      "
    ></span>
    <span
      v-if="column && active"
      class="cogx-dock-entry-button__active-indicator absolute left-0 top-1/2 h-6 w-0.5 -translate-y-1/2 rounded-r bg-primary"
    ></span>
  </button>
</template>
