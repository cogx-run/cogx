<script setup lang="ts">
// 控制中心与工作区主窗共用两栏外壳：顶部固定行为侧栏头部 + 标签栏；
// 侧边栏悬浮在内容区左侧并常驻（窄栏/展开栏），内容区左侧始终保留与侧边栏同宽的 padding。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { PhSidebarSimple } from "@phosphor-icons/vue";
import WindowControlButtons from "@src/components/WindowControlButtons.vue";
import { clampSidebarWidth } from "@src/components/shell/useSidebarPreference";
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
    collapsed: boolean;
    sidebarWidth?: number;
    title?: string;
    block?: string;
  }>(),
  { sidebarWidth: 220, title: "", block: "cogx-window-shell" },
);

const emit = defineEmits<{
  "update:collapsed": [value: boolean];
  "update:sidebarWidth": [value: number];
  "sidebar-resize-end": [];
}>();
const { t } = useI18n();

const RAIL_WIDTH = "60px";
const NARROW_BREAKPOINT = 960;
const initialPlatform = detectInitialPlatform();
applyPlatformAttribute(initialPlatform);
const platform = ref(initialPlatform);
const maximized = ref(false);
const narrow = ref(false);
const overlayOpen = ref(false);
const resizing = ref(false);
let resizeTimer: ReturnType<typeof setTimeout> | null = null;
let stopResize: (() => void) | null = null;

const isMac = computed(() => platform.value === "macos");
const showControls = computed(() => platform.value.length > 0 && !isMac.value);
// 展开态：宽窗看折叠偏好，窄窗看悬浮展开开关。
const expanded = computed(() => (narrow.value ? overlayOpen.value : !props.collapsed));
// 收起或窄窗折叠时统一显示窄栏；侧边栏不会消失。
const rail = computed(() => !expanded.value);
const expandedWidth = computed(() => `${props.sidebarWidth}px`);
const asideWidth = computed(() => (expanded.value ? expandedWidth.value : RAIL_WIDTH));
// 内容区左侧 padding：宽窗跟随侧边栏宽度；窄窗始终保留窄栏宽度，展开的侧边栏改为覆盖内容。
const contentPadding = computed(() => {
  if (narrow.value) {
    return RAIL_WIDTH;
  }
  return expanded.value ? expandedWidth.value : RAIL_WIDTH;
});
const headerLeftWidth = computed(() => {
  if (isMac.value) {
    return narrow.value || props.collapsed ? "124px" : expandedWidth.value;
  }
  if (narrow.value) {
    return RAIL_WIDTH;
  }
  return props.collapsed ? RAIL_WIDTH : expandedWidth.value;
});
const showTitle = computed(() => !narrow.value && expanded.value && props.title.length > 0);

// 拖动侧栏右缘调整展开宽度；松手时通知父级持久化。
function startResize(event: PointerEvent): void {
  if (event.button !== 0) {
    return;
  }
  event.preventDefault();
  stopResize?.();
  const startX = event.clientX;
  const startWidth = props.sidebarWidth;
  resizing.value = true;
  const previousCursor = document.body.style.cursor;
  const previousUserSelect = document.body.style.userSelect;
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
  const onMove = (moveEvent: PointerEvent): void => {
    emit("update:sidebarWidth", clampSidebarWidth(startWidth + moveEvent.clientX - startX));
  };
  const finish = (persist: boolean): void => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    document.body.style.cursor = previousCursor;
    document.body.style.userSelect = previousUserSelect;
    resizing.value = false;
    stopResize = null;
    if (persist) {
      emit("sidebar-resize-end");
    }
  };
  const onUp = (): void => finish(true);
  const onCancel = (): void => finish(true);
  stopResize = () => finish(false);
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
}

function updateNarrow(): void {
  narrow.value = window.innerWidth < NARROW_BREAKPOINT;
  if (!narrow.value) {
    overlayOpen.value = false;
  }
}

function refreshState(): void {
  void fetchWindowState(props.client).then((state) => {
    if (state === null) {
      return;
    }
    platform.value = state.platform;
    maximized.value = state.maximized;
    applyPlatformAttribute(state.platform);
  });
}

function handleResize(): void {
  updateNarrow();
  if (resizeTimer !== null) {
    clearTimeout(resizeTimer);
  }
  resizeTimer = setTimeout(() => {
    resizeTimer = null;
    refreshState();
  }, 100);
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape" && narrow.value && overlayOpen.value) {
    overlayOpen.value = false;
  }
}

function toggleSidebar(): void {
  if (narrow.value) {
    overlayOpen.value = !overlayOpen.value;
    return;
  }
  emit("update:collapsed", !props.collapsed);
}

function closeOverlay(): void {
  if (narrow.value) {
    overlayOpen.value = false;
  }
}

function handleMouseDown(event: MouseEvent): void {
  if (event.button !== 0 || isInteractiveTarget(event)) {
    return;
  }
  void startWindowDragging(props.client);
}

function handleDoubleClick(event: MouseEvent): void {
  if (isInteractiveTarget(event)) {
    return;
  }
  void toggleWindowMaximize(props.client).then((value) => {
    if (value !== null) {
      maximized.value = value;
    }
  });
}

onMounted(() => {
  updateNarrow();
  window.addEventListener("resize", handleResize);
  window.addEventListener("keydown", handleKeydown);
  refreshState();
});

onBeforeUnmount(() => {
  window.removeEventListener("resize", handleResize);
  window.removeEventListener("keydown", handleKeydown);
  stopResize?.();
  if (resizeTimer !== null) {
    clearTimeout(resizeTimer);
    resizeTimer = null;
  }
});
</script>

<template>
  <div
    :class="[
      props.block,
      'cogx-window-shell cogx-window-shell--host flex h-full w-full flex-col overflow-hidden',
    ]"
    data-cogx-shell
    :data-cogx-shell-block="props.block"
  >
    <header
      class="cogx-shell-header"
      data-cogx-titlebar
      data-cogx-shell-header
      :class="{ 'cogx-shell-header--mac': isMac, 'cogx-shell-header--resizing': resizing }"
      @mousedown="handleMouseDown"
      @dblclick="handleDoubleClick"
    >
      <div
        class="cogx-shell-sidebar-header"
        data-cogx-shell-sidebar-header
        :style="{ width: headerLeftWidth }"
      >
        <button
          type="button"
          class="cogx-titlebar__btn cogx-shell-toggle cogx-hover"
          :aria-label="t('shell.toggleSidebar')"
          :aria-expanded="narrow ? overlayOpen : !collapsed"
          :title="t('shell.toggleSidebar')"
          @click="toggleSidebar"
        >
          <PhSidebarSimple aria-hidden="true" />
        </button>
        <span v-if="showTitle" class="cogx-shell-sidebar-title">{{ title }}</span>
      </div>
      <div class="cogx-shell-tabbar" data-cogx-shell-tabbar>
        <slot name="tabs" />
        <WindowControlButtons
          v-if="showControls"
          :client="client"
          :maximized="maximized"
          @maximize="(value: boolean) => (maximized = value)"
        />
      </div>
    </header>
    <div class="relative flex min-h-0 flex-1 overflow-hidden">
      <aside
        class="cogx-shell-sidebar absolute inset-y-0 left-0 z-40 flex flex-col overflow-hidden border-r border-sidebar-border bg-sidebar text-sidebar-foreground transition-[width] duration-200 ease-out"
        data-cogx-sidebar
        data-cogx-shell-sidebar
        :class="{ 'shadow-xl': narrow && overlayOpen }"
        :style="{ width: asideWidth, transition: resizing ? 'none' : undefined }"
      >
        <slot name="sidebar" :rail="rail" :narrow="narrow" :close-overlay="closeOverlay" />
      </aside>
      <div
        v-if="!rail"
        class="cogx-sidebar-resizer"
        data-cogx-sidebar-resizer
        :class="{ 'cogx-sidebar-resizer--dragging': resizing }"
        role="separator"
        aria-orientation="vertical"
        :aria-label="t('shell.resizeSidebar')"
        :title="t('shell.resizeSidebar')"
        :style="{ left: asideWidth }"
        @pointerdown="startResize"
      ></div>
      <main
        class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background"
        data-cogx-shell-main
      >
        <div
          class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden transition-[padding-left] duration-200 ease-out"
          data-cogx-shell-content
          :style="{ paddingLeft: contentPadding, transition: resizing ? 'none' : undefined }"
        >
          <slot />
        </div>
      </main>
      <div
        v-if="narrow && overlayOpen"
        class="absolute inset-0 z-30 bg-black/25"
        @click="overlayOpen = false"
      ></div>
    </div>
  </div>
</template>
