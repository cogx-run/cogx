<script setup lang="ts">
// 独立详情窗口：按类型渲染插件详情、分屏预设编辑或说明书，跟随工作区主题。

import { computed, onBeforeUnmount, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import PluginDetailPanel from "@src/pages/detail/PluginDetailPanel.vue";
import PresetDetailPanel from "@src/pages/detail/PresetDetailPanel.vue";
import ReadmeDetailPanel from "@src/pages/detail/ReadmeDetailPanel.vue";
import { applyThemeLinksEvent } from "@src/theme-links";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  kind: string;
  targetId: string;
}>();

const { t } = useI18n();
const workspaceName = ref("");
const targetTitle = ref("");
const notice = ref<string | null>(null);

const windowTitle = computed(() => {
  if (workspaceName.value.length > 0 && targetTitle.value.length > 0) {
    return `${workspaceName.value} · ${targetTitle.value}`;
  }
  if (targetTitle.value.length > 0) {
    return targetTitle.value;
  }
  return t("detailPage.title");
});

async function loadWorkspace(): Promise<void> {
  try {
    const result = await props.client.api.workspace.get({ workspace_id: props.workspaceId });
    workspaceName.value = result.workspace.name;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function handleTargetTitle(title: string): void {
  targetTitle.value = title;
}

void loadWorkspace();

const eventDisposers = [
  props.client.onPush("language.changed", () => {
    notice.value = null;
  }),
  props.client.onPush("theme.links_changed", (data) => {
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
  <div class="cogx-detail-window flex h-full w-full flex-col overflow-hidden bg-background">
    <WindowTitleBar :client="client" :title="windowTitle" />
    <Alert
      v-if="notice !== null"
      variant="destructive"
      class="shrink-0 rounded-none border-x-0 border-t-0 px-4 py-2"
    >
      <AlertDescription class="text-xs text-destructive">{{ notice }}</AlertDescription>
    </Alert>
    <div class="cogx-detail-window__content min-h-0 flex-1 overflow-y-auto">
      <PluginDetailPanel
        v-if="kind === 'plugin'"
        :client="client"
        :workspace-id="workspaceId"
        :plugin-id="targetId"
        @title="handleTargetTitle"
      />
      <PresetDetailPanel
        v-else-if="kind === 'preset'"
        :client="client"
        :workspace-id="workspaceId"
        :preset-id="targetId"
        @title="handleTargetTitle"
      />
      <ReadmeDetailPanel
        v-else-if="kind === 'theme' || kind === 'ui'"
        :client="client"
        :workspace-id="workspaceId"
        :kind="kind"
        :target-id="targetId"
        @title="handleTargetTitle"
      />
      <div v-else class="cogx-detail-window__unknown p-6 text-sm text-muted-foreground">
        {{ t("detailPage.unknownKind") }}
      </div>
    </div>
  </div>
</template>
