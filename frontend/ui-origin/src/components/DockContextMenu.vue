<script setup lang="ts">
// 插件坞插件右键菜单：查看详情、以 dock / solo / wallpaper 模式运行或重启、停止运行。

import { PhEye, PhMonitor, PhPlay, PhPower, PhSquaresFour, PhAppWindow } from "@phosphor-icons/vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { t } from "@src/i18n";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

defineProps<{ plugin: PluginViewModel }>();

const emit = defineEmits<{
  detail: [];
  "run-mode": [mode: "dock" | "solo" | "wallpaper"];
  "stop-plugin": [];
}>();
</script>

<template>
  <ContextMenuContent bem="cogx-dock-context-menu">
    <ContextMenuItem @select="emit('detail')">
      <PhEye class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.viewDetail") }}</span>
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
    <ContextMenuSeparator />
    <ContextMenuItem v-if="plugin.running" @select="emit('stop-plugin')">
      <PhPower class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.stop") }}</span>
    </ContextMenuItem>
    <ContextMenuItem v-else disabled>
      <PhPlay class="cogx-dock-context-menu__item-icon size-4" />
      <span class="cogx-dock-context-menu__item-label">{{ t("dockMenu.notRunning") }}</span>
    </ContextMenuItem>
  </ContextMenuContent>
</template>
