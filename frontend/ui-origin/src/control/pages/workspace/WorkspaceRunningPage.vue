<script setup lang="ts">
// 工作区 → 运行中的插件：展示运行形态与时长，控制 Solo/Weblet 窗口外观、形态切换与关闭禁用。

import { onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";

type WindowAppearancePatch = Omit<PluginWindowUpdateParams, "workspace_id" | "plugin_id">;
import RunningPluginCard from "@src/control/pages/workspace/RunningPluginCard.vue";
import { withWindowPatch } from "@src/control/pages/workspace/running-format";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, running } = store;

const loading = ref(false);
const pendingPluginId = ref<string | null>(null);
const now = ref(Date.now());
let clockTimer: number | null = null;
// 同一插件的外观更新串行发送，拖动滑块时把连续变更合并成最新一次请求。
const pendingPatches = new Map<string, WindowAppearancePatch>();
const applyingIds = new Set<string>();

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    await store.refreshRunning();
  } finally {
    loading.value = false;
  }
}

const { notice } = usePageNotice();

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

function patchLocalSoloWindow(pluginId: string, patch: Partial<SoloWindowState>): void {
  const next = running.value.slice();
  for (let index = 0; index < next.length; index += 1) {
    const current = next[index];
    if (current === undefined || current.plugin_id !== pluginId || current.solo_window === null) {
      continue;
    }
    next[index] = {
      ...current,
      solo_window: {
        ...current.solo_window,
        ...patch,
      },
    };
    break;
  }
  running.value = next;
}

async function pushAppearance(
  plugin: RunningPluginView,
  patch: WindowAppearancePatch,
): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const previous = pendingPatches.get(plugin.plugin_id);
  if (previous !== undefined) {
    pendingPatches.set(plugin.plugin_id, { ...previous, ...patch });
  } else {
    pendingPatches.set(plugin.plugin_id, patch);
  }
  if (applyingIds.has(plugin.plugin_id)) {
    return;
  }
  applyingIds.add(plugin.plugin_id);
  try {
    let pending = pendingPatches.get(plugin.plugin_id);
    while (pending !== undefined) {
      pendingPatches.delete(plugin.plugin_id);
      try {
        const result = await api.plugin.window.update({
          workspace_id: workspaceId,
          plugin_id: plugin.plugin_id,
          ...pending,
        });
        const updated = result.instance;
        if (updated !== null) {
          const latest = pendingPatches.get(plugin.plugin_id);
          if (latest === undefined) {
            replaceItem(updated);
          } else {
            replaceItem(withWindowPatch(updated, latest));
          }
        }
      } catch (error) {
        notice.value = errorMessage(error);
        pendingPatches.delete(plugin.plugin_id);
        await refresh();
        break;
      }
      pending = pendingPatches.get(plugin.plugin_id);
    }
  } finally {
    applyingIds.delete(plugin.plugin_id);
  }
}

function setAlwaysOnTop(plugin: RunningPluginView, checked: boolean): void {
  patchLocalSoloWindow(plugin.plugin_id, { always_on_top: checked });
  void pushAppearance(plugin, { always_on_top: checked });
}

function setClickThrough(plugin: RunningPluginView, checked: boolean): void {
  patchLocalSoloWindow(plugin.plugin_id, { click_through: checked });
  void pushAppearance(plugin, { click_through: checked });
}

function setTitlebar(plugin: RunningPluginView, checked: boolean): void {
  patchLocalSoloWindow(plugin.plugin_id, { titlebar: checked });
  void pushAppearance(plugin, { titlebar: checked });
}

function setTransparent(plugin: RunningPluginView, checked: boolean): void {
  patchLocalSoloWindow(plugin.plugin_id, { transparent: checked });
  void pushAppearance(plugin, { transparent: checked });
}

function setShowInTaskbar(plugin: RunningPluginView, checked: boolean): void {
  patchLocalSoloWindow(plugin.plugin_id, { show_in_taskbar: checked });
  void pushAppearance(plugin, { show_in_taskbar: checked });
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
    notice.value = errorMessage(error);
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
    const result = await api.plugin.window.center({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
    });
    replaceItem(result.instance);
  });
}

async function toggleDevtools(plugin: RunningPluginView, open: boolean): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    const result = await api.plugin.window.devtools({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      open,
    });
    replaceItem(result.instance);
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
        @close="closePlugin(plugin)"
        @disable="disablePlugin(plugin)"
        @always-on-top="setAlwaysOnTop(plugin, $event)"
        @click-through="setClickThrough(plugin, $event)"
        @titlebar="setTitlebar(plugin, $event)"
        @transparent="setTransparent(plugin, $event)"
        @show-in-taskbar="setShowInTaskbar(plugin, $event)"
        @devtools="toggleDevtools(plugin, $event)"
      />
    </div>
  </PageShell>
</template>
