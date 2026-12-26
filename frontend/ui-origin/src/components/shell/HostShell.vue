<script setup lang="ts">
// 控制中心与工作区主窗共用两栏外壳：顶部固定行为侧栏头部 + 标签栏，下方为侧栏与内容区。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { PhSidebarSimple } from "@phosphor-icons/vue";
import {
  applyPlatformAttribute,
  closeWindow,
  detectInitialPlatform,
  fetchWindowState,
  isInteractiveTarget,
  minimizeWindow,
  startWindowDragging,
  toggleWindowMaximize,
} from "@src/ui/window-chrome";

const props = withDefaults(
  defineProps<{
    client: HostClient;
    collapsed: boolean;
    sidebarWidth?: string;
    hideWhenCollapsed?: boolean;
  }>(),
  { sidebarWidth: "220px", hideWhenCollapsed: false },
);

const emit = defineEmits<{ "update:collapsed": [value: boolean] }>();
const { t } = useI18n();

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
const rail = computed(() => !narrow.value && props.collapsed);
// 折叠后整栏隐藏：用于折叠后没有图标可显示的侧栏（如工作区 Dock 已拆成独立窗口）。
const sidebarHidden = computed(() => !narrow.value && props.collapsed && props.hideWhenCollapsed);
// 侧栏不可见时禁止键盘聚焦：整栏隐藏或窄窗抽屉未打开。
const sidebarInert = computed(() => sidebarHidden.value || (narrow.value && !overlayOpen.value));
const headerLeftWidth = computed(() => {
  if (narrow.value) {
    return isMac.value ? "124px" : "44px";
  }
  if (props.collapsed) {
    return isMac.value ? "124px" : "60px";
  }
  return props.sidebarWidth;
});
const sidebarStyle = computed<Record<string, string>>((): Record<string, string> => {
  if (narrow.value) {
    return {};
  }
  if (sidebarHidden.value) {
    return { width: "0px", borderRightWidth: "0px" };
  }
  return { width: props.collapsed ? "60px" : props.sidebarWidth };
});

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

function handleMinimize(): void {
  void minimizeWindow(props.client);
}

function handleToggleMaximize(): void {
  void toggleWindowMaximize(props.client).then((value) => {
    if (value !== null) {
      maximized.value = value;
    }
  });
}

function handleClose(): void {
  void closeWindow(props.client);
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
          class="cogx-titlebar__btn cogx-shell-toggle"
          :aria-label="t('shell.toggleSidebar')"
          :aria-expanded="narrow ? overlayOpen : !collapsed"
          @click="toggleSidebar"
        >
          <PhSidebarSimple aria-hidden="true" />
        </button>
      </div>
      <div class="cogx-shell-tabbar">
        <slot name="tabs" />
        <div v-if="showControls" class="cogx-titlebar__controls">
          <button
            type="button"
            class="cogx-titlebar__btn"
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
            type="button"
            class="cogx-titlebar__btn"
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
            class="cogx-titlebar__btn cogx-titlebar__btn--close"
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
      </div>
    </header>
    <div class="relative flex min-h-0 flex-1 overflow-hidden">
      <div
        v-if="narrow && overlayOpen"
        class="absolute inset-0 z-30 bg-black/25"
        @click="overlayOpen = false"
      ></div>
      <aside
        class="cogx-shell-sidebar flex shrink-0 flex-col overflow-hidden border-r border-sidebar-border bg-sidebar text-sidebar-foreground"
        :class="
          narrow
            ? [
                'cogx-shell-sidebar-overlay absolute inset-y-0 left-0 z-40 w-[240px] shadow-xl transition-transform duration-200 ease-out',
                overlayOpen ? 'translate-x-0' : '-translate-x-full',
              ]
            : ['relative z-10 transition-[width] duration-200 ease-out']
        "
        :style="sidebarStyle"
        :inert="sidebarInert"
        :aria-hidden="sidebarInert"
      >
        <slot name="sidebar" :rail="rail" :narrow="narrow" :close-overlay="closeOverlay" />
      </aside>
      <main class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background">
        <slot />
      </main>
    </div>
  </div>
</template>
