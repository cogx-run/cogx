<script setup lang="ts">
// 文件/目录右键菜单：创建文件、预览、已配置的打开方式、系统默认打开、在资源管理器中显示与在独立窗口打开。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { fileManagerName } from "@src/ui/file-manager";
import { PhAppWindow, PhEye, PhFilePlus, PhFolderOpen, PhMonitor } from "@phosphor-icons/vue";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import LauncherIcon from "@src/components/LauncherIcon.vue";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from "@src/components/ui/context-menu";

const props = withDefaults(
  defineProps<{
    openers: LauncherView[];
    showPreview?: boolean;
    showOpenWindow?: boolean;
    directory?: boolean;
  }>(),
  { showPreview: false, showOpenWindow: true, directory: false },
);

const emit = defineEmits<{
  "create-file": [];
  "open-preview": [];
  "open-with": [launcherId: string];
  "open-system": [];
  reveal: [];
  "open-window": [];
}>();

const { t } = useI18n();

// 预览项只在文件菜单出现。
const showPreviewItem = computed(() => props.showPreview && !props.directory);
// 打开方式里已含内置资源管理器时，不再单列「在资源管理器中显示」，避免同一程序重复出现。
const showRevealItem = computed(
  () => !props.openers.some((launcher) => launcher.launcher_id === "explorer"),
);
// 「在资源管理器中显示」按平台显示内置文件管理器名称（macOS 为访达）。
const revealLabel = computed(() =>
  t("fileMenu.openFolder", {
    name: fileManagerName.value ?? t("fileMenu.fileManagerFallback"),
  }),
);
const showWindowItem = computed(() => props.showOpenWindow && !props.directory);
</script>

<template>
  <ContextMenuContent bem="cogx-file-context-menu">
    <ContextMenuItem @select="emit('create-file')">
      <PhFilePlus class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.createFile") }}</span>
    </ContextMenuItem>
    <ContextMenuSeparator />
    <ContextMenuItem v-if="showPreviewItem" @select="emit('open-preview')">
      <PhEye class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openPreview") }}</span>
    </ContextMenuItem>
    <ContextMenuItem
      v-for="launcher in openers"
      :key="launcher.launcher_id"
      @select="emit('open-with', launcher.launcher_id)"
    >
      <LauncherIcon
        :icon="launcher.icon"
        :name="launcher.name"
        class="cogx-file-context-menu__item-icon"
        size-class="size-4"
      />
      <span class="cogx-file-context-menu__item-label">
        {{ t("fileMenu.openWith", { name: launcher.name }) }}
      </span>
    </ContextMenuItem>
    <ContextMenuSeparator v-if="showPreviewItem || openers.length > 0" />
    <ContextMenuItem @select="emit('open-system')">
      <PhMonitor class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openSystem") }}</span>
    </ContextMenuItem>
    <ContextMenuItem v-if="showRevealItem" @select="emit('reveal')">
      <PhFolderOpen class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ revealLabel }}</span>
    </ContextMenuItem>
    <ContextMenuItem v-if="showWindowItem" @select="emit('open-window')">
      <PhAppWindow class="cogx-file-context-menu__item-icon size-4" />
      <span class="cogx-file-context-menu__item-label">{{ t("fileMenu.openWindow") }}</span>
    </ContextMenuItem>
  </ContextMenuContent>
</template>
