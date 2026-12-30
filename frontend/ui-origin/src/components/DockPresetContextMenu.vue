<script setup lang="ts">
// 插件坞分屏预设右键菜单：查看详情、以 dock / solo / wallpaper 模式启动或重启、停止运行。

import { computed } from "vue";
import {
  PhAppWindow,
  PhArrowClockwise,
  PhEye,
  PhMonitor,
  PhPlay,
  PhPower,
  PhSquaresFour,
} from "@phosphor-icons/vue";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

const props = defineProps<{ preset: PresetView }>();

const emit = defineEmits<{
  detail: [];
  "run-mode": [mode: "dock" | "solo" | "wallpaper"];
  "stop-preset": [];
}>();

const running = computed(() => props.preset.running);
const modeIcon = computed(() => (running.value ? PhArrowClockwise : null));

// 按运行状态取菜单文案：已运行显示“重启”，未运行显示“启动”。
function modeLabel(mode: "dock" | "solo" | "wallpaper"): string {
  if (running.value) {
    if (mode === "dock") {
      return t("dockMenu.runDockRestart");
    }
    if (mode === "solo") {
      return t("dockMenu.runSoloRestart");
    }
    return t("dockMenu.runWallpaperRestart");
  }
  if (mode === "dock") {
    return t("dockMenu.runDock");
  }
  if (mode === "solo") {
    return t("dockMenu.runSolo");
  }
  return t("dockMenu.runWallpaper");
}
</script>

<template>
  <ContextMenuContent bem="cogx-dock-preset-context-menu">
    <ContextMenuItem @select="emit('detail')">
      <PhEye class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{ t("dockMenu.viewDetail") }}</span>
    </ContextMenuItem>
    <ContextMenuSeparator />
    <ContextMenuItem @select="emit('run-mode', 'dock')">
      <component
        :is="modeIcon ?? PhSquaresFour"
        class="cogx-dock-preset-context-menu__item-icon size-4"
      />
      <span class="cogx-dock-preset-context-menu__item-label">{{ modeLabel("dock") }}</span>
    </ContextMenuItem>
    <ContextMenuItem @select="emit('run-mode', 'solo')">
      <component
        :is="modeIcon ?? PhAppWindow"
        class="cogx-dock-preset-context-menu__item-icon size-4"
      />
      <span class="cogx-dock-preset-context-menu__item-label">{{ modeLabel("solo") }}</span>
    </ContextMenuItem>
    <ContextMenuItem @select="emit('run-mode', 'wallpaper')">
      <component
        :is="modeIcon ?? PhMonitor"
        class="cogx-dock-preset-context-menu__item-icon size-4"
      />
      <span class="cogx-dock-preset-context-menu__item-label">{{ modeLabel("wallpaper") }}</span>
    </ContextMenuItem>
    <ContextMenuSeparator />
    <ContextMenuItem v-if="running" @select="emit('stop-preset')">
      <PhPower class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{ t("dockMenu.stop") }}</span>
    </ContextMenuItem>
    <ContextMenuItem v-else disabled>
      <PhPlay class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{ t("dockMenu.notRunning") }}</span>
    </ContextMenuItem>
  </ContextMenuContent>
</template>
