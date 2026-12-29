<script setup lang="ts">
// 插件坞分屏预设右键菜单：跳转设置、以 dock / solo / wallpaper 模式运行与停止运行。

import { PhGear, PhMonitor, PhPower, PhSquaresFour, PhAppWindow } from "@phosphor-icons/vue";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

defineProps<{ preset: PresetView }>();

const emit = defineEmits<{
  "open-settings": [];
  "run-mode": [mode: "dock" | "solo" | "wallpaper"];
  "stop-preset": [];
}>();
</script>

<template>
  <ContextMenuContent bem="cogx-dock-preset-context-menu">
    <ContextMenuItem @select="emit('open-settings')">
      <PhGear class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{
        t("dockMenu.openSettings")
      }}</span>
    </ContextMenuItem>
    <ContextMenuSeparator />
    <ContextMenuItem @select="emit('run-mode', 'dock')">
      <PhSquaresFour class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{ t("dockMenu.runDock") }}</span>
    </ContextMenuItem>
    <ContextMenuItem @select="emit('run-mode', 'solo')">
      <PhAppWindow class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{ t("dockMenu.runSolo") }}</span>
    </ContextMenuItem>
    <ContextMenuItem @select="emit('run-mode', 'wallpaper')">
      <PhMonitor class="cogx-dock-preset-context-menu__item-icon size-4" />
      <span class="cogx-dock-preset-context-menu__item-label">{{
        t("dockMenu.runWallpaper")
      }}</span>
    </ContextMenuItem>
    <template v-if="preset.running">
      <ContextMenuSeparator />
      <ContextMenuItem @select="emit('stop-preset')">
        <PhPower class="cogx-dock-preset-context-menu__item-icon size-4" />
        <span class="cogx-dock-preset-context-menu__item-label">{{ t("dockMenu.stop") }}</span>
      </ContextMenuItem>
    </template>
  </ContextMenuContent>
</template>
