<script setup lang="ts">
// 工作区主窗窄侧栏：插件坞与文件列表两个图标按钮，hover 时在旁侧展开竖向长条浮层，浮层内容可滚动。

import { computed, onBeforeUnmount, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostClient } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  PhArrowClockwise,
  PhArrowSquareIn,
  PhFolderOpen,
  PhSquaresFour,
} from "@phosphor-icons/vue";
import DockBar from "@src/components/DockBar.vue";
import WorkspaceExplorer from "@src/components/workspace/WorkspaceExplorer.vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  plugins: PluginViewModel[];
  presets: PresetView[];
  launchers: LauncherView[];
  dock: DockConfig;
  activePluginId: string | null;
  activePresetId: string | null;
  dockDetached: boolean;
  ready?: boolean;
  openersFor?: (path: string) => LauncherView[];
  directoryOpeners?: LauncherView[];
}>();

const emit = defineEmits<{
  "select-plugin": [plugin: PluginViewModel];
  "select-preset": [preset: PresetView];
  "select-launcher": [launcher: LauncherView];
  reorder: [items: DockItem[]];
  "open-plugin-detail": [plugin: PluginViewModel];
  "run-plugin-mode": [plugin: PluginViewModel, mode: "dock" | "solo" | "wallpaper"];
  "stop-plugin": [plugin: PluginViewModel];
  "open-preset-detail": [preset: PresetView];
  "run-preset-mode": [preset: PresetView, mode: "dock" | "solo" | "wallpaper"];
  "stop-preset": [preset: PresetView];
  "open-file": [path: string, name: string];
  "open-with": [path: string, launcherId: string];
  "open-system": [path: string];
  reveal: [path: string];
  "open-window": [path: string];
  discover: [];
  "attach-dock": [];
}>();

const { t } = useI18n();
type PopoverKind = "dock" | "files";

const popover = ref<PopoverKind | null>(null);
const popoverLeft = ref(68);
const popoverTop = ref(8);
const popoverMaxHeight = ref(240);
const explorerRef = ref<{ refresh: () => Promise<void>; rootLoading: boolean } | null>(null);
let closeTimer: ReturnType<typeof setTimeout> | null = null;

const popoverStyle = computed<Record<string, string>>(() => ({
  left: `${popoverLeft.value}px`,
  top: `${popoverTop.value}px`,
  maxHeight: `${popoverMaxHeight.value}px`,
}));

function clearCloseTimer(): void {
  if (closeTimer !== null) {
    clearTimeout(closeTimer);
    closeTimer = null;
  }
}

// 打开浮层并根据图标按钮位置计算悬浮坐标与最大高度，保证不超过窗口高度。
function openPopover(kind: PopoverKind, event: PointerEvent | MouseEvent): void {
  clearCloseTimer();
  const target = event.currentTarget;
  if (target instanceof HTMLElement) {
    const rect = target.getBoundingClientRect();
    const margin = 8;
    const top = Math.max(margin, Math.min(rect.top, window.innerHeight - margin - 160));
    popoverLeft.value = rect.right + 10;
    popoverTop.value = top;
    popoverMaxHeight.value = Math.max(120, window.innerHeight - top - margin);
  }
  popover.value = kind;
}

function scheduleClose(): void {
  clearCloseTimer();
  closeTimer = setTimeout(() => {
    closeTimer = null;
    popover.value = null;
  }, 160);
}

function cancelClose(): void {
  clearCloseTimer();
}

function closePopover(): void {
  clearCloseTimer();
  popover.value = null;
}

function refreshExplorer(): void {
  void explorerRef.value?.refresh();
}

onBeforeUnmount(() => {
  closePopover();
});
</script>

<template>
  <div class="cogx-workspace-rail flex min-h-0 flex-1 flex-col items-center gap-2 px-0 py-2">
    <button
      v-if="props.dockDetached"
      type="button"
      class="cogx-workspace-rail__attach-dock-button cogx-hover cogx-hover--subtle flex size-10 items-center justify-center rounded-lg text-sidebar-foreground"
      :title="t('workspaceDock.attach')"
      :aria-label="t('workspaceDock.attach')"
      @click="emit('attach-dock')"
    >
      <PhArrowSquareIn class="size-5 shrink-0" aria-hidden="true" />
    </button>
    <button
      v-else
      type="button"
      class="cogx-workspace-rail__dock-button cogx-hover cogx-hover--subtle flex size-10 items-center justify-center rounded-lg text-sidebar-foreground"
      :title="t('workspaceDock.title')"
      :aria-label="t('workspaceDock.title')"
      :aria-expanded="popover === 'dock'"
      @pointerenter="openPopover('dock', $event)"
      @pointerleave="scheduleClose"
      @click="openPopover('dock', $event)"
    >
      <PhSquaresFour class="size-5 shrink-0" aria-hidden="true" />
    </button>
    <button
      type="button"
      class="cogx-workspace-rail__files-button cogx-hover cogx-hover--subtle flex size-10 items-center justify-center rounded-lg text-sidebar-foreground"
      :title="t('workspaceExplorer.title')"
      :aria-label="t('workspaceExplorer.title')"
      :aria-expanded="popover === 'files'"
      @pointerenter="openPopover('files', $event)"
      @pointerleave="scheduleClose"
      @click="openPopover('files', $event)"
    >
      <PhFolderOpen class="size-5 shrink-0" aria-hidden="true" />
    </button>
  </div>
  <Teleport to="body">
    <div
      v-show="popover === 'dock' && !props.dockDetached"
      class="cogx-workspace-rail__popover cogx-rail-popover"
      :style="popoverStyle"
      data-workspace-rail-popover="dock"
      @pointerenter="cancelClose"
      @pointerleave="scheduleClose"
    >
      <div class="cogx-workspace-rail__popover-header cogx-rail-popover__header">
        <span class="flex min-w-0 items-center gap-1.5">
          <PhSquaresFour class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="truncate">{{ t("workspaceDock.title") }}</span>
        </span>
      </div>
      <div class="cogx-workspace-rail__popover-body cogx-rail-popover__body">
        <DockBar
          :plugins="props.plugins"
          :presets="props.presets"
          :launchers="props.launchers"
          :dock="props.dock"
          :active-plugin-id="props.activePluginId"
          :active-preset-id="props.activePresetId"
          :ready="props.ready !== false"
          @select-plugin="(plugin: PluginViewModel) => emit('select-plugin', plugin)"
          @select-preset="(preset: PresetView) => emit('select-preset', preset)"
          @select-launcher="(launcher: LauncherView) => emit('select-launcher', launcher)"
          @reorder="(items: DockItem[]) => emit('reorder', items)"
          @open-plugin-detail="(plugin: PluginViewModel) => emit('open-plugin-detail', plugin)"
          @run-plugin-mode="
            (plugin: PluginViewModel, mode: 'dock' | 'solo' | 'wallpaper') =>
              emit('run-plugin-mode', plugin, mode)
          "
          @stop-plugin="(plugin: PluginViewModel) => emit('stop-plugin', plugin)"
          @open-preset-detail="(preset: PresetView) => emit('open-preset-detail', preset)"
          @run-preset-mode="
            (preset: PresetView, mode: 'dock' | 'solo' | 'wallpaper') =>
              emit('run-preset-mode', preset, mode)
          "
          @stop-preset="(preset: PresetView) => emit('stop-preset', preset)"
          @discover="() => emit('discover')"
        />
      </div>
    </div>
    <div
      v-show="popover === 'files'"
      class="cogx-workspace-rail__popover cogx-rail-popover"
      :style="popoverStyle"
      data-workspace-rail-popover="files"
      @pointerenter="cancelClose"
      @pointerleave="scheduleClose"
    >
      <div class="cogx-workspace-rail__popover-header cogx-rail-popover__header">
        <span class="flex min-w-0 items-center gap-1.5">
          <PhFolderOpen class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="truncate">{{ t("workspaceExplorer.title") }}</span>
        </span>
        <button
          type="button"
          class="cogx-workspace-rail__explorer-refresh-button cogx-hover cogx-hover--subtle flex size-5 items-center justify-center rounded text-muted-foreground"
          :title="t('workspaceExplorer.refresh')"
          :aria-label="t('workspaceExplorer.refresh')"
          @click.stop="refreshExplorer"
        >
          <PhArrowClockwise
            class="size-3.5"
            :class="{ 'animate-spin': explorerRef?.rootLoading === true }"
            aria-hidden="true"
          />
        </button>
      </div>
      <div class="cogx-workspace-rail__popover-body cogx-rail-popover__body">
        <WorkspaceExplorer
          ref="explorerRef"
          :client="props.client"
          :workspace-id="props.workspaceId"
          :openers-for="props.openersFor"
          :directory-openers="props.directoryOpeners"
          @open-file="(path: string, name: string) => emit('open-file', path, name)"
          @open-with="(path: string, launcherId: string) => emit('open-with', path, launcherId)"
          @open-system="(path: string) => emit('open-system', path)"
          @reveal="(path: string) => emit('reveal', path)"
          @open-window="(path: string) => emit('open-window', path)"
        />
      </div>
    </div>
  </Teleport>
</template>
