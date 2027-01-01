<script setup lang="ts">
// 工作区 → 运行中的插件：只展示运行形态、时长与状态，提供运行操作与独立详情入口。

import { onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import RunningPluginCard from "@src/control/pages/workspace/RunningPluginCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, running } = store;

const loading = ref(false);
const pendingPluginId = ref<string | null>(null);
const now = ref(Date.now());
let clockTimer: number | null = null;

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    await store.refreshRunning();
  } finally {
    loading.value = false;
  }
}

const { setNotice } = usePageNotice();

function replaceItem(plugin: RunningPluginView): void {
  const next = running.value.slice();
  for (let index = 0; index < next.length; index += 1) {
    const current = next[index];
    if (current !== undefined && current.plugin_id === plugin.plugin_id) {
      next[index] = plugin;
      break;
    }
  }
  running.value = next;
}

// 统一执行单插件操作：同一时间只允许一个请求，防止重复点击产生竞态。
async function runPluginAction(
  plugin: RunningPluginView,
  operation: () => Promise<void>,
): Promise<void> {
  if (pendingPluginId.value !== null) {
    return;
  }
  pendingPluginId.value = plugin.plugin_id;
  try {
    await operation();
  } catch (error) {
    setNotice(errorMessage(error));
    await refresh();
  } finally {
    pendingPluginId.value = null;
  }
}

async function centerWindow(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    const result = await api.instance.center({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
    });
    replaceItem(result);
  });
}

// 打开独立插件详情窗口，外观等设置统一在详情页查看。
async function openDetail(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    await api.view.open_detail({
      workspace_id: workspaceId,
      kind: "plugin",
      target_id: plugin.plugin_id,
      title: plugin.title,
    });
  });
}

async function switchMode(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const target = plugin.mode === "solo" ? "dock" : "solo";
  await runPluginAction(plugin, async () => {
    await api.plugin.run({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      mode: target,
    });
    await store.refreshRunning();
  });
}

// 定位运行中的插件：按当前形态重新唤醒并聚焦，不改变已有形态。
async function locatePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    await api.plugin.run({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
    await store.refreshRunning();
  });
}

async function closePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    await api.plugin.close({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
    await store.refreshRunning();
  });
}

async function disablePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    await api.plugin.update({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      enabled: false,
    });
    await store.refreshRunning();
  });
}

onMounted(() => {
  clockTimer = window.setInterval(() => {
    if (running.value.length > 0) {
      now.value = Date.now();
    }
  }, 1000);
});

onBeforeUnmount(() => {
  if (clockTimer !== null) {
    window.clearInterval(clockTimer);
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-workspace-running"
    :title="t('workspaceRunning.title')"
    :description="t('workspaceRunning.desc')"
  >
    <template #actions>
      <Button
        variant="outline"
        bem="cogx-page-workspace-running__refresh-button"
        :loading="loading"
        @click="refresh"
      >
        {{ t("workspaceRunning.refresh") }}
      </Button>
    </template>
    <EmptyState v-if="!loading && running.length === 0" :title="t('workspaceRunning.empty')" />
    <div class="cogx-page-workspace-running__list flex flex-col gap-2">
      <RunningPluginCard
        v-for="plugin in running"
        :key="plugin.plugin_id"
        :plugin="plugin"
        :now="now"
        :busy="pendingPluginId === plugin.plugin_id"
        @switch-mode="switchMode(plugin)"
        @center="centerWindow(plugin)"
        @locate="locatePlugin(plugin)"
        @detail="openDetail(plugin)"
        @close="closePlugin(plugin)"
        @disable="disablePlugin(plugin)"
      />
    </div>
  </PageShell>
</template>
