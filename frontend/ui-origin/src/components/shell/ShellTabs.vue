<script setup lang="ts">
// 外壳标签条：固定宽度标签横向排列，顶部常驻窄滚动条，滚轮横向滚动，支持关闭与键盘切换。

import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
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
}>();

const { t } = useI18n();
const scroller = ref<HTMLElement | null>(null);
const track = ref<HTMLElement | null>(null);
const scrollLeft = ref(0);
const scrollWidth = ref(0);
const clientWidth = ref(0);
const trackWidth = ref(0);
let resizeObserver: ResizeObserver | null = null;

const canScroll = computed(() => scrollWidth.value > clientWidth.value + 1);

// 顶部滚动条滑块：宽度按可视比例，位置按滚动进度映射到预留左右安全区的轨道。
const thumbStyle = computed((): Record<string, string> => {
  if (!canScroll.value) {
    return { display: "none" };
  }
  const width = Math.max(28, (clientWidth.value / scrollWidth.value) * trackWidth.value);
  const usable = Math.max(1, trackWidth.value - width);
  const maxScroll = scrollWidth.value - clientWidth.value;
  const offset = maxScroll > 0 ? (scrollLeft.value / maxScroll) * usable : 0;
  return { display: "block", width: `${width}px`, transform: `translateX(${offset}px)` };
});

// 同步滚动指标；标签增删、窗口缩放与滚动后都会调用。
function updateMetrics(): void {
  const element = scroller.value;
  if (element === null) {
    return;
  }
  scrollLeft.value = element.scrollLeft;
  scrollWidth.value = element.scrollWidth;
  clientWidth.value = element.clientWidth;
  trackWidth.value = track.value?.clientWidth ?? element.clientWidth;
}

function onScroll(): void {
  const element = scroller.value;
  if (element !== null) {
    scrollLeft.value = element.scrollLeft;
  }
}

// 滚轮纵向位移转成横向滚动；触控板横向滑动原样透传。
function onWheel(event: WheelEvent): void {
  const element = scroller.value;
  if (element === null) {
    return;
  }
  const max = element.scrollWidth - element.clientWidth;
  if (max <= 0) {
    return;
  }
  const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
  if (delta === 0) {
    return;
  }
  event.preventDefault();
  element.scrollLeft = Math.min(max, Math.max(0, element.scrollLeft + delta));
}

// 拖动或点击顶部滚动条：按轨道比例换算成横向滚动。
function onScrollbarPointerDown(event: PointerEvent): void {
  const element = scroller.value;
  const trackElement = track.value;
  if (element === null || trackElement === null) {
    return;
  }
  const max = element.scrollWidth - element.clientWidth;
  const rect = trackElement.getBoundingClientRect();
  if (max <= 0 || rect.width <= 0) {
    return;
  }
  event.preventDefault();
  const thumbWidth = Math.max(28, (element.clientWidth / element.scrollWidth) * rect.width);
  const usable = Math.max(1, rect.width - thumbWidth);
  const clickX = event.clientX - rect.left;
  const thumbLeft = (element.scrollLeft / element.scrollWidth) * rect.width;
  let startX = event.clientX;
  if (clickX < thumbLeft || clickX > thumbLeft + thumbWidth) {
    const target = Math.min(usable, Math.max(0, clickX - thumbWidth / 2));
    element.scrollLeft = (target / usable) * max;
    startX = event.clientX;
  }
  const startScroll = element.scrollLeft;
  const onMove = (moveEvent: PointerEvent): void => {
    const ratio = (moveEvent.clientX - startX) / usable;
    element.scrollLeft = Math.min(max, Math.max(0, startScroll + ratio * max));
  };
  const onUp = (): void => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

// 激活标签变化或标签列表变化后，把激活标签滚动到可视区域。
function revealActiveTab(): void {
  const element = scroller.value;
  if (element === null || props.activeId === null) {
    return;
  }
  const target = element.querySelector<HTMLElement>(
    `[data-tab-id="${CSS.escape(props.activeId)}"]`,
  );
  if (target === null) {
    return;
  }
  const targetRect = target.getBoundingClientRect();
  const viewRect = element.getBoundingClientRect();
  if (targetRect.left < viewRect.left) {
    element.scrollLeft -= viewRect.left - targetRect.left;
  } else if (targetRect.right > viewRect.right) {
    element.scrollLeft += targetRect.right - viewRect.right;
  }
  updateMetrics();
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

watch(
  () => [props.tabs.length, props.activeId],
  () => {
    void nextTick(() => {
      revealActiveTab();
      updateMetrics();
    });
  },
  { immediate: true },
);

watch(
  () => props.tabs.map((tab) => `${tab.id}:${tab.title}`).join("|"),
  () => {
    void nextTick(updateMetrics);
  },
);

onMounted(() => {
  const element = scroller.value;
  if (element !== null) {
    element.addEventListener("wheel", onWheel, { passive: false });
    resizeObserver = new ResizeObserver(() => {
      updateMetrics();
    });
    resizeObserver.observe(element);
    if (track.value !== null) {
      resizeObserver.observe(track.value);
    }
  }
  updateMetrics();
});

onBeforeUnmount(() => {
  scroller.value?.removeEventListener("wheel", onWheel);
  resizeObserver?.disconnect();
  resizeObserver = null;
});
</script>

<template>
  <div class="cogx-shell-tabs">
    <div
      ref="track"
      class="cogx-shell-tabs__scrollbar"
      :class="{ 'cogx-shell-tabs__scrollbar--hidden': !canScroll }"
      aria-hidden="true"
      @pointerdown="onScrollbarPointerDown"
    >
      <div class="cogx-shell-tabs__thumb" :style="thumbStyle"></div>
    </div>
    <div ref="scroller" class="cogx-shell-tabs__row" role="tablist" @scroll="onScroll">
      <div
        v-for="tab in tabs"
        :key="tab.id"
        role="tab"
        tabindex="0"
        data-no-drag="true"
        :data-tab-id="tab.id"
        class="cogx-shell-tab cogx-hover cogx-hover--subtle"
        :class="{
          'cogx-shell-tab--active': tab.id === activeId,
          'cogx-shell-tab--icon': tab.iconOnly === true,
        }"
        :aria-selected="tab.id === activeId"
        :aria-label="tab.title"
        :title="tab.title"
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
        <span v-if="tab.iconOnly !== true" class="cogx-shell-tab__title">{{ tab.title }}</span>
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
    </div>
  </div>
</template>
