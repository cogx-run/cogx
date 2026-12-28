<script setup lang="ts">
// 插件坞插件右键菜单：跳转设置、启动/关闭与按 Solo/Dock 模式启动或重启。

import { computed } from "vue";
import { PhArrowsClockwise, PhGear, PhPlay, PhPower } from "@phosphor-icons/vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { t } from "@src/i18n";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

const props = defineProps<{ plugin: PluginViewModel }>();

const emit = defineEmits<{
  "open-settings": [];
  "start-plugin": [mode: "default" | "solo" | "dock"];
  "close-plugin": [];
  "restart-plugin": [mode: "solo" | "dock"];
}>();

const canRestartSolo = computed(() => props.plugin.running && props.plugin.running_mode !== "solo");
const canRestartDock = computed(
  () => props.plugin.running && !props.plugin.is_weblet && props.plugin.running_mode !== "dock",
);
</script>

<template>
  <ContextMenuContent>
    <ContextMenuItem @select="emit('open-settings')">
      <PhGear class="size-4" />
      <span>{{ t("dockMenu.openSettings") }}</span>
    </ContextMenuItem>
    <ContextMenuSeparator />
    <template v-if="plugin.running">
      <ContextMenuItem @select="emit('close-plugin')">
        <PhPower class="size-4" />
        <span>{{ t("dockMenu.close") }}</span>
      </ContextMenuItem>
      <ContextMenuItem v-if="canRestartSolo" @select="emit('restart-plugin', 'solo')">
        <PhArrowsClockwise class="size-4" />
        <span>{{ t("dockMenu.restartSolo") }}</span>
      </ContextMenuItem>
      <ContextMenuItem v-if="canRestartDock" @select="emit('restart-plugin', 'dock')">
        <PhArrowsClockwise class="size-4" />
        <span>{{ t("dockMenu.restartDock") }}</span>
      </ContextMenuItem>
    </template>
    <template v-else>
      <ContextMenuItem @select="emit('start-plugin', 'default')">
        <PhPlay class="size-4" />
        <span>{{ t("dockMenu.start") }}</span>
      </ContextMenuItem>
      <ContextMenuItem v-if="!plugin.is_weblet" @select="emit('start-plugin', 'solo')">
        <PhPlay class="size-4" />
        <span>{{ t("dockMenu.startSolo") }}</span>
      </ContextMenuItem>
      <ContextMenuItem v-if="!plugin.is_weblet" @select="emit('start-plugin', 'dock')">
        <PhPlay class="size-4" />
        <span>{{ t("dockMenu.startDock") }}</span>
      </ContextMenuItem>
    </template>
  </ContextMenuContent>
</template>
