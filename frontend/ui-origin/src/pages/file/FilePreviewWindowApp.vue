<script setup lang="ts">
// 独立文件预览窗口：标题栏右键菜单提供已配置启动器与系统默认打开，内容复用只读预览组件。

import { computed, onBeforeUnmount, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { useWorkspaceFileOpen } from "@src/ui/use-workspace-file-open";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import { ContextMenu, ContextMenuTrigger } from "@src/components/ui/context-menu";
import FileContextMenu from "@src/components/workspace/FileContextMenu.vue";
import FilePreview from "@src/components/workspace/FilePreview.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { applyThemeLinksEvent } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  path: string;
}>();

const fileOpen = useWorkspaceFileOpen(props.client, props.workspaceId);
const notice = ref<string | null>(null);
const fileName = computed(() => props.path.split("/").pop() ?? props.path);

function reportError(error: unknown): void {
  notice.value = errorMessage(error);
}

function openWith(launcherId: string): void {
  notice.value = null;
  void fileOpen.openWith(props.path, launcherId).catch(reportError);
}

function openSystem(): void {
  notice.value = null;
  void fileOpen.openWithSystem(props.path).catch(reportError);
}

function reveal(): void {
  notice.value = null;
  void fileOpen.reveal(props.path).catch(reportError);
}

void fileOpen.load().catch(reportError);

const eventDisposers = [
  props.client.onPush("language-changed", () => {
    notice.value = null;
  }),
  props.client.onPush("theme-links", (data) => {
    applyThemeLinksEvent(data);
  }),
];

onBeforeUnmount(() => {
  for (const dispose of eventDisposers) {
    dispose();
  }
});
</script>

<template>
  <div class="cogx-file-window flex h-full w-full flex-col overflow-hidden bg-background">
    <ContextMenu>
      <ContextMenuTrigger as-child>
        <div class="cogx-file-window__titlebar shrink-0">
          <WindowTitleBar :client="client" :title="fileName" />
        </div>
      </ContextMenuTrigger>
      <FileContextMenu
        :openers="fileOpen.openersFor(path)"
        :show-open-window="false"
        @open-with="openWith"
        @open-system="openSystem"
        @reveal="reveal"
      />
    </ContextMenu>
    <Alert
      v-if="notice !== null"
      variant="destructive"
      class="cogx-file-window__toast fixed bottom-4 right-4 z-[200] w-auto max-w-sm rounded-md px-3 py-2 shadow-lg"
    >
      <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
    </Alert>
    <div class="cogx-file-window__content min-h-0 flex-1 overflow-hidden">
      <FilePreview
        :client="client"
        :workspace-id="workspaceId"
        :path="path"
        :title="fileName"
        standalone
      />
    </div>
  </div>
</template>
