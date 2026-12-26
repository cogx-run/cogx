<script setup lang="ts">
// 外壳标签条：标签浮动在标签栏上等分宽度，支持拖动排序与关闭按钮。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { PhX } from "@phosphor-icons/vue";
import type { ShellTab } from "@src/components/shell/types";

const props = defineProps<{
  tabs: ShellTab[];
  activeId: string | null;
}>();

const emit = defineEmits<{
  select: [id: string];
  close: [id: string];
  reorder: [ids: string[]];
}>();

const { t } = useI18n();
const draggedId = ref<string | null>(null);

function onDragStart(id: string, event: DragEvent): void {
  draggedId.value = id;
  event.dataTransfer?.setData("text/plain", id);
  if (event.dataTransfer !== null) {
    event.dataTransfer.effectAllowed = "move";
  }
}

function onDrop(targetId: string, event: DragEvent): void {
  event.preventDefault();
  const sourceId = draggedId.value ?? event.dataTransfer?.getData("text/plain") ?? null;
  draggedId.value = null;
  if (sourceId === null || sourceId === targetId) {
    return;
  }
  const ids = props.tabs.map((tab) => tab.id);
  const fromIndex = ids.indexOf(sourceId);
  const toIndex = ids.indexOf(targetId);
  if (fromIndex < 0 || toIndex < 0) {
    return;
  }
  const moved = ids[fromIndex];
  if (moved === undefined) {
    return;
  }
  ids.splice(fromIndex, 1);
  ids.splice(toIndex, 0, moved);
  emit("reorder", ids);
}

// 键盘左右方向键在标签间切换，首尾循环。
function selectByOffset(id: string, offset: number): void {
  const index = props.tabs.findIndex((tab) => tab.id === id);
  if (index < 0 || props.tabs.length === 0) {
    return;
  }
  const count = props.tabs.length;
  const next = props.tabs[(index + offset + count) % count];
  if (next !== undefined) {
    emit("select", next.id);
  }
}
</script>

<template>
  <div class="cogx-shell-tabs" role="tablist">
    <div
      v-for="tab in tabs"
      :key="tab.id"
      role="tab"
      tabindex="0"
      draggable="true"
      data-no-drag="true"
      class="cogx-shell-tab"
      :class="{ 'cogx-shell-tab--active': tab.id === activeId }"
      :aria-selected="tab.id === activeId"
      :title="tab.title"
      @click="emit('select', tab.id)"
      @keydown.enter.prevent="emit('select', tab.id)"
      @keydown.space.prevent="emit('select', tab.id)"
      @keydown.left.prevent="selectByOffset(tab.id, -1)"
      @keydown.right.prevent="selectByOffset(tab.id, 1)"
      @dragstart="onDragStart(tab.id, $event)"
      @dragover.prevent
      @drop="onDrop(tab.id, $event)"
    >
      <span class="cogx-shell-tab__title">{{ tab.title }}</span>
      <button
        v-if="tab.closable !== false"
        type="button"
        class="cogx-shell-tab__close"
        :aria-label="t('shell.closeTab')"
        @click.stop="emit('close', tab.id)"
      >
        <PhX class="size-3" aria-hidden="true" />
      </button>
    </div>
  </div>
</template>
