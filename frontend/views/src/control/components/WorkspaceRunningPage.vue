<script setup lang="ts">
// 工作区 → 运行中的插件：展示运行形态与时长，控制 Solo/Weblet 窗口外观、形态切换与关闭禁用。

import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { SoloWindowState } from "@shared/types/SoloWindowState";
import type { WindowAppearancePatch } from "@host-api/host-types";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@host-api/error";
import RunningSoloAppearance from "@src/control/components/RunningSoloAppearance.vue";
import {
  formatDuration,
  modeText,
  stateText,
  withWindowPatch,
} from "@src/control/components/running-format";
import { formatBytes } from "@src/ui/format";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, domain, activeMenu } = store;

const running = ref<RunningPluginView[]>([]);
const notice = ref<string | null>(null);
const loading = ref(false);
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
    const list = await api.plugin.runtime.list(workspaceId);
    if (selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    running.value = list;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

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
        const updated = await api.plugin.runtime.window.update(
          workspaceId,
          plugin.plugin_id,
          pending,
        );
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

function setFrame(plugin: RunningPluginView, checked: boolean): void {
  if (plugin.is_weblet) {
    return;
  }
  patchLocalSoloWindow(plugin.plugin_id, { frame: checked });
  void pushAppearance(plugin, { frame: checked });
}

function setOpacity(plugin: RunningPluginView, percent: number): void {
  if (!Number.isFinite(percent)) {
    return;
  }
  const opacity = Number((Math.min(100, Math.max(10, percent)) / 100).toFixed(2));
  patchLocalSoloWindow(plugin.plugin_id, { opacity });
  void pushAppearance(plugin, { opacity });
}

function setBackgroundColor(plugin: RunningPluginView, color: string): void {
  const normalized = color.toUpperCase();
  patchLocalSoloWindow(plugin.plugin_id, { background_color: normalized });
  void pushAppearance(plugin, { background_color: normalized });
}

function clearBackgroundColor(plugin: RunningPluginView): void {
  patchLocalSoloWindow(plugin.plugin_id, { background_color: null });
  void pushAppearance(plugin, { background_color: null });
}

async function centerWindow(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  try {
    const updated = await api.plugin.runtime.window.center(workspaceId, plugin.plugin_id);
    replaceItem(updated);
    notice.value = t("workspaceRunning.centeredNotice", { title: plugin.title });
  } catch (error) {
    notice.value = errorMessage(error);
    await refresh();
  }
}

async function toggleDevtools(plugin: RunningPluginView, open: boolean): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  try {
    const updated = await api.plugin.runtime.window.devtools(workspaceId, plugin.plugin_id, open);
    replaceItem(updated);
    notice.value = t(open ? "workspaceRunning.devtoolsOpened" : "workspaceRunning.devtoolsClosed", {
      title: plugin.title,
    });
  } catch (error) {
    notice.value = errorMessage(error);
    await refresh();
  }
}

async function switchMode(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const target = plugin.mode === "solo" ? "dock" : "solo";
  try {
    await api.plugin.runtime.window.switchMode(workspaceId, plugin.plugin_id, target);
    notice.value = t(
      target === "solo" ? "workspaceRunning.switchedSolo" : "workspaceRunning.switchedDock",
      { title: plugin.title },
    );
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
    await refresh();
  }
}

async function closePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  try {
    await api.plugin.close(workspaceId, plugin.plugin_id);
    notice.value = t("workspaceRunning.closedNotice", { title: plugin.title });
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function disablePlugin(plugin: RunningPluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  try {
    await api.plugin.update(workspaceId, plugin.plugin_id, { enabled: false });
    notice.value = t("workspaceRunning.disabledNotice", { title: plugin.title });
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

const listener = (event: string): void => {
  if (event === "plugins-changed") {
    scheduleRefresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "running") {
    notice.value = null;
    void refresh();
  }
});

onMounted(() => {
  store.pushListeners.add(listener);
  clockTimer = window.setInterval(() => {
    now.value = Date.now();
  }, 1000);
  void refresh();
});

onBeforeUnmount(() => {
  store.pushListeners.delete(listener);
  if (clockTimer !== null) {
    window.clearInterval(clockTimer);
  }
  if (refreshTimer !== null) {
    window.clearTimeout(refreshTimer);
  }
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspaceRunning.title") }}</h2>
        <p class="text-xs text-slate-500">{{ t("workspaceRunning.desc") }}</p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="refresh"
      >
        {{ t("workspaceRunning.refresh") }}
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspaceRunning.loading") }}</p>
    <p v-else-if="running.length === 0" class="text-xs text-slate-400">
      {{ t("workspaceRunning.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="plugin in running"
        :key="plugin.plugin_id"
        class="flex flex-col gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-1.5">
              <p class="truncate text-xs font-medium text-slate-900">{{ plugin.title }}</p>
              <span
                class="rounded px-1.5 py-0.5 text-[10px]"
                :class="
                  plugin.mode === 'solo' ? 'bg-sky-100 text-sky-700' : 'bg-slate-200 text-slate-600'
                "
              >
                {{ modeText(plugin, t) }}
              </span>
              <span
                v-if="plugin.is_weblet"
                class="rounded bg-indigo-100 px-1.5 py-0.5 text-[10px] text-indigo-700"
              >
                Weblet
              </span>
              <span
                v-if="plugin.preset_id !== null"
                class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
              >
                {{ t("workspaceRunning.presetTag", { id: plugin.preset_id }) }}
              </span>
            </div>
            <p class="truncate text-[11px] text-slate-500">
              {{ plugin.plugin_id }} ·
              {{
                t("workspaceRunning.runningFor", {
                  duration: formatDuration(plugin.started_at, now, t),
                })
              }}
              · {{ t("workspaceRunning.stateLabel", { state: stateText(plugin.state, t) }) }}
              <template v-if="plugin.memory_bytes !== null">
                ·
                {{
                  t("workspaceRunning.memoryEstimate", { size: formatBytes(plugin.memory_bytes) })
                }}
              </template>
            </p>
          </div>
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              v-if="!plugin.is_weblet"
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="switchMode(plugin)"
            >
              {{
                plugin.mode === "solo"
                  ? t("workspaceRunning.switchToDock")
                  : t("workspaceRunning.switchToSolo")
              }}
            </button>
            <button
              v-if="plugin.mode === 'solo'"
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="centerWindow(plugin)"
            >
              {{ t("workspaceRunning.center") }}
            </button>
            <button
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="closePlugin(plugin)"
            >
              {{ t("workspaceRunning.closePlugin") }}
            </button>
            <button
              type="button"
              class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
              @click="disablePlugin(plugin)"
            >
              {{ t("workspaceRunning.disablePlugin") }}
            </button>
          </div>
        </div>

        <RunningSoloAppearance
          v-if="plugin.mode === 'solo' && plugin.solo_window !== null"
          :solo-window="plugin.solo_window"
          :is-weblet="plugin.is_weblet"
          :devtools-open="plugin.devtools_open"
          @always-on-top="setAlwaysOnTop(plugin, $event)"
          @click-through="setClickThrough(plugin, $event)"
          @frame="setFrame(plugin, $event)"
          @devtools="toggleDevtools(plugin, $event)"
          @opacity="setOpacity(plugin, $event)"
          @background-color="setBackgroundColor(plugin, $event)"
          @clear-background="clearBackgroundColor(plugin)"
        />
        <p v-else-if="plugin.mode === 'dock'" class="text-[11px] text-slate-400">
          {{ t("workspaceRunning.dockHint") }}
        </p>
      </div>
    </div>
  </section>
</template>
