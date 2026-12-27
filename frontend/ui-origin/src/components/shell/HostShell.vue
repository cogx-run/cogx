<script setup lang="ts">
// 控制中心与工作区主窗共用两栏外壳：顶部固定行为侧栏头部 + 标签栏；
// 侧边栏悬浮在内容区左侧并常驻（窄栏/展开栏），内容区左侧始终保留与侧边栏同宽的 padding。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { PhSidebarSimple } from "@phosphor-icons/vue";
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
    collapsed: boolean;
    sidebarWidth?: string;
    title?: string;
  }>(),
  { sidebarWidth: "220px", title: "" },
);

const emit = defineEmits<{ "update:collapsed": [value: boolean] }>();
const { t } = useI18n();

const RAIL_WIDTH = "60px";
const NARROW_BREAKPOINT = 960;
const initialPlatform = detectInitialPlatform();
applyPlatformAttribute(initialPlatform);
const platform = ref(initialPlatform);
const maximized = ref(false);
const narrow = ref(false);
const overlayOpen = ref(false);
let resizeTimer: ReturnType<typeof setTimeout> | null = null;

const isMac = computed(() => platform.value === "macos");
const showControls = computed(() => platform.value.length > 0 && !isMac.value);
// 展开态：宽窗看折叠偏好，窄窗看悬浮展开开关。
const expanded = computed(() => (narrow.value ? overlayOpen.value : !props.collapsed));
// 收起或窄窗折叠时统一显示窄栏；侧边栏不会消失。
const rail = computed(() => !expanded.value);
const sidebarWidth = computed(() => (expanded.value ? props.sidebarWidth : RAIL_WIDTH));
// 内容区左侧 padding：宽窗跟随侧边栏宽度；窄窗始终保留窄栏宽度，展开的侧边栏改为覆盖内容。
const contentPadding = computed(() => {
  if (narrow.value) {
    return RAIL_WIDTH;
  }
  return expanded.value ? props.sidebarWidth : RAIL_WIDTH;
});
const headerLeftWidth = computed(() => {
  if (isMac.value) {
    return narrow.value || props.collapsed ? "124px" : props.sidebarWidth;
  }
  if (narrow.value) {
    return RAIL_WIDTH;
  }
  return props.collapsed ? RAIL_WIDTH : props.sidebarWidth;
});
const showTitle = computed(() => !narrow.value && expanded.value && props.title.length > 0);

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
  if (resizeTimer !== null) {
    clearTimeout(resizeTimer);
    resizeTimer = null;
  }
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--host flex h-screen w-screen flex-col overflow-hidden"
  >
    <header
      class="cogx-shell-header"
      :class="{ 'cogx-shell-header--mac': isMac }"
      @mousedown="handleMouseDown"
      @dblclick="handleDoubleClick"
    >
      <div class="cogx-shell-sidebar-header" :style="{ width: headerLeftWidth }">
        <button
          type="button"
          class="cogx-titlebar__btn cogx-shell-toggle cogx-hover"
          :aria-label="t('shell.toggleSidebar')"
          :aria-expanded="narrow ? overlayOpen : !collapsed"
          @click="toggleSidebar"
        >
          <PhSidebarSimple aria-hidden="true" />
        </button>
        <span v-if="showTitle" class="cogx-shell-sidebar-title">{{ title }}</span>
      </div>
      <div class="cogx-shell-tabbar">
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
        :class="{ 'shadow-xl': narrow && overlayOpen }"
        :style="{ width: sidebarWidth }"
      >
        <slot name="sidebar" :rail="rail" :narrow="narrow" :close-overlay="closeOverlay" />
      </aside>
      <main class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background">
        <div
          class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden transition-[padding-left] duration-200 ease-out"
          :style="{ paddingLeft: contentPadding }"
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
