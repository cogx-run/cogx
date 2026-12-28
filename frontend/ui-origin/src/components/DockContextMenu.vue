<script setup lang="ts">
// 插件坞插件右键菜单：跳转设置、以 dock / solo / wallpaper 模式运行与停止运行。

import {
  PhGear,
  PhMonitor,
  PhPlay,
  PhPower,
  PhSquaresFour,
  PhAppWindow,
} from "@phosphor-icons/vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { t } from "@src/i18n";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

defineProps<{ plugin: PluginViewModel }>();

const emit = defineEmits<{
  "open-settings": [];
  "run-mode": [mode: "dock" | "solo" | "wallpaper"];
  "stop-plugin": [];
}>();
</script>

<template>
  <ContextMenuContent bem="cogx-dock-context-menu">
    <ContextMenuItem @select="emit('open-settings')">
      <PhGear class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.openSettings") }}</span>
    </ContextMenuItem>
    <ContextMenuSeparator />
    <ContextMenuItem v-if="!plugin.is_weblet" @select="emit('run-mode', 'dock')">
      <PhSquaresFour class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.runDock") }}</span>
    </ContextMenuItem>
    <ContextMenuItem @select="emit('run-mode', 'solo')">
      <PhAppWindow class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.runSolo") }}</span>
    </ContextMenuItem>
    <ContextMenuItem v-if="!plugin.is_weblet" @select="emit('run-mode', 'wallpaper')">
      <PhMonitor class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.runWallpaper") }}</span>
    </ContextMenuItem>
    <template v-if="plugin.running">
      <ContextMenuSeparator />
      <ContextMenuItem @select="emit('stop-plugin')">
        <PhPower class="cogx-dock-context-menu__item-icon size-4" />
        <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.stop") }}</span>
      </ContextMenuItem>
    </template>
    <template v-else>
      <ContextMenuSeparator />
      <ContextMenuItem disabled>
        <PhPlay class="cogx-dock-context-menu__item-icon size-4" />
        <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.notRunning") }}</span>
      </ContextMenuItem>
    </template>
  </ContextMenuContent>
</template>
