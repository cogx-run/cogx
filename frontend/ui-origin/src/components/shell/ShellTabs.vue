<script setup lang="ts">
// 外壳标签条：标签在最大与最小宽度间自适应，放不下时末尾显示溢出按钮并 hover 展开全部标签下拉框。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { PhCheck, PhDotsThree, PhX } from "@phosphor-icons/vue";
import { computeTabsLayout } from "@src/components/shell/tab-layout";
import type { ShellTab } from "@src/components/shell/types";
import { ContextMenu, ContextMenuTrigger } from "@src/components/ui/context-menu";

const props = defineProps<{
  tabs: ShellTab[];
  activeId: string | null;
  reorderable?: boolean;
}>();

const emit = defineEmits<{
  select: [id: string];
  close: [id: string];
  reorder: [fromId: string, toId: string];
}>();

const { t } = useI18n();
const root = ref<HTMLElement | null>(null);
const availableWidth = ref(0);
const overflowOpen = ref(false);
const draggingId = ref<string | null>(null);
const dragOverId = ref<string | null>(null);
let resizeObserver: ResizeObserver | null = null;
let overflowCloseTimer: ReturnType<typeof setTimeout> | null = null;

/// 鼠标离开溢出区域后延迟收起下拉框，避免从按钮移入面板时闪断。
const OVERFLOW_CLOSE_DELAY_MS = 120;

// 按当前可用宽度计算可见标签、标签宽度与是否需要溢出按钮。
const layout = computed(() => computeTabsLayout(props.tabs, props.activeId, availableWidth.value));

function updateAvailableWidth(): void {
  const element = root.value;
  if (element !== null) {
    availableWidth.value = element.clientWidth;
  }
}

function clearOverflowTimer(): void {
  if (overflowCloseTimer !== null) {
    clearTimeout(overflowCloseTimer);
    overflowCloseTimer = null;
  }
}

// 鼠标进入溢出标签或下拉框时保持展开。
function openOverflowMenu(): void {
  clearOverflowTimer();
  overflowOpen.value = true;
}

// 鼠标离开溢出区域并经过短暂延迟后收起下拉框。
function scheduleOverflowClose(): void {
  clearOverflowTimer();
  overflowCloseTimer = setTimeout(() => {
    overflowCloseTimer = null;
    overflowOpen.value = false;
  }, OVERFLOW_CLOSE_DELAY_MS);
}

function closeOverflowMenu(): void {
  clearOverflowTimer();
  overflowOpen.value = false;
}

// 在下拉框内切换标签；按需求保持下拉框打开，直到鼠标移出。
function selectFromOverflow(id: string): void {
  emit("select", id);
}

// 标签拖动开始：记录被拖动标签标识。
function onDragStart(id: string, event: DragEvent): void {
  if (props.reorderable !== true) {
    return;
  }
  draggingId.value = id;
  if (event.dataTransfer !== null) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", id);
  }
}

// 拖动经过其他标签：标记落点并允许放置。
function onDragOver(id: string, event: DragEvent): void {
  if (props.reorderable !== true || draggingId.value === null) {
    return;
  }
  event.preventDefault();
  if (event.dataTransfer !== null) {
    event.dataTransfer.dropEffect = "move";
  }
  dragOverId.value = id;
}

// 放下标签：仅当落点与拖动源不同时发出重排事件。
function onDrop(id: string, event: DragEvent): void {
  if (props.reorderable !== true) {
    return;
  }
  event.preventDefault();
  const fromId = draggingId.value;
  draggingId.value = null;
  dragOverId.value = null;
  if (fromId !== null && fromId !== id) {
    emit("reorder", fromId, id);
  }
}

// 拖动结束或取消时清理状态。
function onDragEnd(): void {
  draggingId.value = null;
  dragOverId.value = null;
}

// 键盘左右方向键在所有标签间循环切换。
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

watch(
  () => layout.value.overflow,
  (overflow: boolean) => {
    if (!overflow) {
      closeOverflowMenu();
    }
  },
);

onMounted(() => {
  const element = root.value;
  if (element !== null) {
    resizeObserver = new ResizeObserver(() => {
      updateAvailableWidth();
    });
    resizeObserver.observe(element);
  }
  updateAvailableWidth();
});

onBeforeUnmount(() => {
  clearOverflowTimer();
  closeOverflowMenu();
  resizeObserver?.disconnect();
  resizeObserver = null;
});
</script>

<template>
  <div ref="root" class="cogx-shell-tabs" data-cogx-tabs>
    <div class="cogx-shell-tabs__row" data-cogx-tabs-row role="tablist">
      <ContextMenu v-for="tab in layout.visibleTabs" :key="tab.id">
        <ContextMenuTrigger as-child>
          <div
            role="tab"
            tabindex="0"
            data-no-drag="true"
            data-cogx-tab
            :data-cogx-active="tab.id === activeId ? 'true' : null"
            :data-tab-id="tab.id"
            class="cogx-shell-tab cogx-hover cogx-hover--subtle"
            :class="{
              'cogx-shell-tab--active': tab.id === activeId,
              'cogx-shell-tab--no-close': tab.closable === false,
              'cogx-shell-tab--drag-over': dragOverId === tab.id && draggingId !== tab.id,
            }"
            :draggable="props.reorderable === true"
            :style="{ width: `${layout.tabWidth}px` }"
            :aria-selected="tab.id === activeId"
            :aria-label="tab.title"
            :title="tab.title"
            @dragstart="onDragStart(tab.id, $event)"
            @dragover="onDragOver(tab.id, $event)"
            @drop="onDrop(tab.id, $event)"
            @dragend="onDragEnd"
            @click="emit('select', tab.id)"
            @keydown.enter.prevent="emit('select', tab.id)"
            @keydown.space.prevent="emit('select', tab.id)"
            @keydown.left.prevent="selectByOffset(tab.id, -1)"
            @keydown.right.prevent="selectByOffset(tab.id, 1)"
          >
            <component
              :is="tab.icon"
              v-if="tab.icon !== undefined"
              class="size-3.5 shrink-0"
              aria-hidden="true"
            />
            <span class="cogx-shell-tab__title">{{ tab.title }}</span>
            <button
              v-if="tab.closable !== false"
              type="button"
              class="cogx-shell-tab__close cogx-hover cogx-hover--subtle"
              :aria-label="t('shell.closeTab')"
              @click.stop="emit('close', tab.id)"
            >
              <PhX class="size-3" aria-hidden="true" />
            </button>
          </div>
        </ContextMenuTrigger>
        <slot v-if="$slots['tab-menu'] !== undefined" name="tab-menu" :tab="tab" />
      </ContextMenu>
      <div
        v-if="layout.overflow"
        class="cogx-tab-overflow"
        @pointerenter="openOverflowMenu"
        @pointerleave="scheduleOverflowClose"
      >
        <button
          type="button"
          data-no-drag="true"
          class="cogx-shell-tab cogx-shell-tab--overflow cogx-hover cogx-hover--subtle"
          :class="{ 'cogx-shell-tab--active': overflowOpen }"
          :aria-label="t('shell.allTabs')"
          :aria-expanded="overflowOpen"
          :title="t('shell.allTabs')"
          @click="openOverflowMenu"
        >
          <PhDotsThree class="size-4 shrink-0" aria-hidden="true" />
        </button>
        <div
          v-if="overflowOpen"
          class="cogx-tab-overflow__menu"
          :class="{ 'cogx-tab-overflow__menu--start': layout.visibleTabs.length === 0 }"
          role="menu"
          :aria-label="t('shell.allTabs')"
        >
          <button
            v-for="tab in tabs"
            :key="`overflow-${tab.id}`"
            type="button"
            role="menuitemradio"
            :aria-checked="tab.id === activeId"
            class="cogx-tab-overflow__item cogx-hover cogx-hover--subtle"
            :class="{ 'cogx-tab-overflow__item--active': tab.id === activeId }"
            @click="selectFromOverflow(tab.id)"
          >
            <component
              :is="tab.icon"
              v-if="tab.icon !== undefined"
              class="size-3.5 shrink-0"
              aria-hidden="true"
            />
            <span class="cogx-tab-overflow__title">{{ tab.title }}</span>
            <PhCheck v-if="tab.id === activeId" class="size-3.5 shrink-0" aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
