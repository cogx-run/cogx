<script setup lang="ts">
// 工作区 → 运行中的插件：展示运行形态与时长，控制 Solo/Weblet 窗口外观、形态切换与关闭禁用。

import { onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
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
const { selectedWorkspaceId } = store;

const running = ref<RunningPluginView[]>([]);
const loading = ref(false);
const pendingPluginId = ref<string | null>(null);
const now = ref(Date.now());
let clockTimer: number | null = null;
let refreshTimer: number | null = null;
// 同一插件的外观更新串行发送，拖动滑块时把连续变更合并成最新一次请求。
const pendingPatches = new Map<string, WindowAppearancePatch>();
const applyingIds = new Set<string>();

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    running.value = [];
    return;
  }
  if (running.value.length === 0) {
    loading.value = true;
  }
  try {
    const result = await api.plugin.runtime.list({ workspace_id: workspaceId });
    if (selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    running.value = result.instances;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

const { notice } = usePageNotice(refresh);

// 合并推送触发的短时间多次刷新，避免拖动滑块时反复重建列表。
function scheduleRefresh(): void {
  if (refreshTimer !== null) {
    window.clearTimeout(refreshTimer);
  }
  refreshTimer = window.setTimeout(() => {
    refreshTimer = null;
    void refresh();
  }, 150);
}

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
        const result = await api.plugin.runtime.window.set({
          workspace_id: workspaceId,
          plugin_id: plugin.plugin_id,
          ...pending,
        });
        const updated = result.instance;
        const latest = pendingPatches.get(plugin.plugin_id);
        if (latest === undefined) {
          replaceItem(updated);
        } else {
          replaceItem(withWindowPatch(updated, latest));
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
    const result = await api.plugin.runtime.window.center({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
    });
    replaceItem(result.instance);
    notice.value = t("workspaceRunning.centeredNotice", { title: plugin.title });
  });
}

async function toggleDevtools(plugin: RunningPluginView, open: boolean): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    const result = await api.plugin.runtime.window.devtools({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      open,
    });
    replaceItem(result.instance);
    notice.value = t(open ? "workspaceRunning.devtoolsOpened" : "workspaceRunning.devtoolsClosed", {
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
    await api.plugin.runtime.window.switch_mode({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      mode: target,
    });
    notice.value = t(
      target === "solo" ? "workspaceRunning.switchedSolo" : "workspaceRunning.switchedDock",
      { title: plugin.title },
    );
    await refresh();
  });
}

async function closePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    await api.plugin.close({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
    notice.value = t("workspaceRunning.closedNotice", { title: plugin.title });
    await refresh();
  });
}

async function disablePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await runPluginAction(plugin, async () => {
    await api.plugin.set({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      enabled: false,
    });
    notice.value = t("workspaceRunning.disabledNotice", { title: plugin.title });
    await refresh();
  });
}

useActivePage({
  domain: "workspace",
  menu: "running",
  refresh,
  pushEvents: ["plugins-changed"],
  onPush: scheduleRefresh,
  onActivate: () => {
    notice.value = null;
  },
});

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
  if (refreshTimer !== null) {
    window.clearTimeout(refreshTimer);
  }
});
</script>

<template>
  <PageShell :title="t('workspaceRunning.title')" :description="t('workspaceRunning.desc')">
    <template #actions>
      <Button variant="outline" :loading="loading" @click="refresh">
        {{ t("workspaceRunning.refresh") }}
      </Button>
    </template>
    <p v-if="loading" class="text-sm text-muted-foreground">{{ t("workspaceRunning.loading") }}</p>
    <EmptyState v-else-if="running.length === 0" :title="t('workspaceRunning.empty')" />
    <div class="flex flex-col gap-2">
      <RunningPluginCard
        v-for="plugin in running"
        :key="plugin.plugin_id"
        :plugin="plugin"
        :now="now"
        :busy="pendingPluginId === plugin.plugin_id"
        @switch-mode="switchMode(plugin)"
        @center="centerWindow(plugin)"
        @close="closePlugin(plugin)"
        @disable="disablePlugin(plugin)"
        @always-on-top="setAlwaysOnTop(plugin, $event)"
        @click-through="setClickThrough(plugin, $event)"
        @titlebar="setTitlebar(plugin, $event)"
        @transparent="setTransparent(plugin, $event)"
        @devtools="toggleDevtools(plugin, $event)"
      />
    </div>
  </PageShell>
</template>
