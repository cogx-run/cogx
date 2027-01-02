<script setup lang="ts">
// CogX 工坊 → 工作区私有源：按工作区名称分标签，展示工作区信息与私有插件卡片。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { Button } from "@src/components/ui/button";
import { Spinner } from "@src/components/ui/spinner";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import WorkspaceSourcePanel from "@src/control/components/WorkspaceSourcePanel.vue";

const { t } = useI18n();
const store = useControlStore();
const workspaces = computed(() => store.workspaces.value);

const ready = ref(false);
const selectedId = ref("");

// 工作区列表变化时保持选中标签有效：当前工作区被移除则回落到第一个。
watch(
  workspaces,
  (list) => {
    if (list.some((item) => item.workspace_id === selectedId.value)) {
      return;
    }
    selectedId.value = list[0]?.workspace_id ?? "";
  },
  { immediate: true },
);

onMounted(async () => {
  try {
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } finally {
    ready.value = true;
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-workshop-workspace-sources"
    :title="t('workshopNav.workspaceSource')"
    :description="t('workshopWorkspaceSource.pageDesc')"
  >
    <div
      v-if="!ready"
      class="cogx-page-workshop-workspace-sources__loading flex min-h-24 items-center justify-center"
    >
      <Spinner class="size-5 text-muted-foreground" />
    </div>
    <EmptyState
      v-else-if="workspaces.length === 0"
      :title="t('workshopWorkspaceSource.noWorkspace')"
    />
    <template v-else>
      <div
        class="cogx-page-workshop-workspace-sources__tabs flex flex-wrap gap-1 border-b border-border pb-2"
      >
        <Button
          v-for="workspace in workspaces"
          :key="workspace.workspace_id"
          variant="ghost"
          bem="cogx-page-workshop-workspace-sources__tab"
          :class="selectedId === workspace.workspace_id ? 'bg-primary/10 text-primary' : ''"
          :aria-pressed="selectedId === workspace.workspace_id"
          @click="selectedId = workspace.workspace_id"
        >
          {{ workspace.name }}
        </Button>
      </div>
      <WorkspaceSourcePanel v-if="selectedId.length > 0" :workspace-id="selectedId" />
    </template>
  </PageShell>
</template>
