<script setup lang="ts">
// 文件右键菜单：预览、已配置的打开方式、系统默认打开、在资源管理器中显示与在独立窗口打开。

import { useI18n } from "vue-i18n";
import { PhAppWindow, PhEye, PhFolderOpen, PhMonitor } from "@phosphor-icons/vue";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

withDefaults(
  defineProps<{
    openers: LauncherView[];
    showPreview?: boolean;
    showOpenWindow?: boolean;
  }>(),
  { showPreview: false, showOpenWindow: true },
);

const emit = defineEmits<{
  "open-preview": [];
  "open-with": [launcherId: string];
  "open-system": [];
  reveal: [];
  "open-window": [];
}>();

const { t } = useI18n();
</script>

<template>
  <ContextMenuContent bem="cogx-file-context-menu">
    <ContextMenuItem v-if="showPreview" @select="emit('open-preview')">
      <PhEye class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openPreview") }}</span>
    </ContextMenuItem>
    <ContextMenuItem
      v-for="launcher in openers"
      :key="launcher.launcher_id"
      @select="emit('open-with', launcher.launcher_id)"
    >
      <PhAppWindow class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">
        {{ t("fileMenu.openWith", { name: launcher.name }) }}
      </span>
    </ContextMenuItem>
    <ContextMenuSeparator v-if="showPreview || openers.length > 0" />
    <ContextMenuItem @select="emit('open-system')">
      <PhMonitor class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openSystem") }}</span>
    </ContextMenuItem>
    <ContextMenuItem @select="emit('reveal')">
      <PhFolderOpen class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openFolder") }}</span>
    </ContextMenuItem>
    <ContextMenuItem v-if="showOpenWindow" @select="emit('open-window')">
      <PhAppWindow class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openWindow") }}</span>
    </ContextMenuItem>
  </ContextMenuContent>
</template>
