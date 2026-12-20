<script setup lang="ts">
// 工作区 → 运行中的插件：展示运行形态与时长，控制 Solo/Weblet 窗口外观、形态切换与关闭禁用。

import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { RunningPluginView } from "@shared/types/RunningPluginView";
import type { SoloWindowState } from "@shared/types/SoloWindowState";
import type { WindowAppearancePatch } from "@src/api/host-types";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import { formatBytes } from "@src/ui/format";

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

function modeText(plugin: RunningPluginView): string {
  if (plugin.mode === "solo") {
    return plugin.is_weblet ? "Weblet 小窗" : "独立小窗";
  }
  return "主窗停靠";
}

function stateText(state: string): string {
  if (state === "ready") {
    return "运行中";
  }
  if (state === "loading") {
    return "启动中";
  }
  return state;
}

function opacityPercent(plugin: RunningPluginView): number {
  if (plugin.solo_window === null) {
    return 100;
  }
  return Math.round(plugin.solo_window.opacity * 100);
}

function backgroundText(plugin: RunningPluginView): string {
  if (plugin.solo_window === null || plugin.solo_window.background_color === null) {
    return "默认背景";
  }
  return plugin.solo_window.background_color;
}

// 把运行时长格式化为中文可读文本；缺少启动时间显示破折号。
function formatDuration(startedAt: number | null): string {
  if (startedAt === null) {
    return "—";
  }
  const totalSeconds = Math.max(0, Math.floor((now.value - startedAt) / 1000));
  if (totalSeconds < 60) {
    return `${totalSeconds} 秒`;
  }
  const totalMinutes = Math.floor(totalSeconds / 60);
  if (totalMinutes < 60) {
    return `${totalMinutes} 分 ${totalSeconds % 60} 秒`;
  }
  const totalHours = Math.floor(totalMinutes / 60);
  if (totalHours < 24) {
    return `${totalHours} 小时 ${totalMinutes % 60} 分`;
  }
  const totalDays = Math.floor(totalHours / 24);
  return `${totalDays} 天 ${totalHours % 24} 小时`;
}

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
    const list = await api.listRunningPlugins(workspaceId);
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

// 把待发送的外观补丁合入响应结果，避免拖动过程中旧响应把滑块值顶回去。
function withWindowPatch(
  plugin: RunningPluginView,
  patch: WindowAppearancePatch,
): RunningPluginView {
  if (plugin.solo_window === null) {
    return plugin;
  }
  const solo: SoloWindowState = { ...plugin.solo_window };
  if (patch.always_on_top !== undefined) {
    solo.always_on_top = patch.always_on_top;
  }
  if (patch.click_through !== undefined) {
    solo.click_through = patch.click_through;
  }
  if (patch.frame !== undefined) {
    solo.frame = patch.frame;
  }
  if (patch.opacity !== undefined) {
    solo.opacity = patch.opacity;
  }
  if (patch.background_color !== undefined) {
    solo.background_color =
      patch.background_color === null ? null : patch.background_color.toUpperCase();
  }
  return {
    ...plugin,
    solo_window: solo,
  };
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
        const updated = await api.setWindowAppearance(workspaceId, plugin.plugin_id, pending);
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

function onOpacityInput(plugin: RunningPluginView, event: Event): void {
  const input = event.target as HTMLInputElement;
  const percent = Number(input.value);
  if (!Number.isFinite(percent)) {
    return;
  }
  const opacity = Number((Math.min(100, Math.max(10, percent)) / 100).toFixed(2));
  patchLocalSoloWindow(plugin.plugin_id, { opacity });
  void pushAppearance(plugin, { opacity });
}

function onBackgroundColorInput(plugin: RunningPluginView, event: Event): void {
  const input = event.target as HTMLInputElement;
  const color = input.value.toUpperCase();
  patchLocalSoloWindow(plugin.plugin_id, { background_color: color });
  void pushAppearance(plugin, { background_color: color });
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
    const updated = await api.centerPluginWindow(workspaceId, plugin.plugin_id);
    replaceItem(updated);
    notice.value = `已将 ${plugin.title} 拉回主显示器中央`;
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
    const updated = await api.setWindowDevtools(workspaceId, plugin.plugin_id, open);
    replaceItem(updated);
    notice.value = `已${open ? "打开" : "关闭"} ${plugin.title} 开发者工具`;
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
    await api.switchPluginMode(workspaceId, plugin.plugin_id, target);
    notice.value =
      target === "solo" ? `已把 ${plugin.title} 弹出为独立小窗` : `已把 ${plugin.title} 收回主窗`;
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
    await api.closePlugin(workspaceId, plugin.plugin_id);
    notice.value = `已关闭插件 ${plugin.title}`;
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
    await api.setPluginEnabled(workspaceId, plugin.plugin_id, false);
    notice.value = `已禁用插件 ${plugin.title}`;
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
        <h2 class="text-sm font-semibold text-slate-900">运行中的插件</h2>
        <p class="text-xs text-slate-500">
          只列正在跑的实例。切换形态会保留令牌重启；关闭 Dock 插件只会卸载页面，不影响主窗与预设。
        </p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="refresh"
      >
        刷新列表
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">正在加载…</p>
    <p v-else-if="running.length === 0" class="text-xs text-slate-400">当前没有运行中的插件。</p>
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
                {{ modeText(plugin) }}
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
                预设 {{ plugin.preset_id }}
              </span>
            </div>
            <p class="truncate text-[11px] text-slate-500">
              {{ plugin.plugin_id }} · 已运行 {{ formatDuration(plugin.started_at) }} · 状态
              {{ stateText(plugin.state) }}
              <template v-if="plugin.memory_bytes !== null">
                · 内存估算 {{ formatBytes(plugin.memory_bytes) }}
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
              {{ plugin.mode === "solo" ? "收回主窗" : "弹出为独立小窗" }}
            </button>
            <button
              v-if="plugin.mode === 'solo'"
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="centerWindow(plugin)"
            >
              出界居中
            </button>
            <button
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="closePlugin(plugin)"
            >
              关闭插件
            </button>
            <button
              type="button"
              class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
              @click="disablePlugin(plugin)"
            >
              禁用插件
            </button>
          </div>
        </div>

        <div
          v-if="plugin.mode === 'solo' && plugin.solo_window !== null"
          class="flex flex-col gap-2 rounded border border-slate-200 bg-white p-2.5"
        >
          <div class="flex flex-wrap items-center gap-x-4 gap-y-1.5 text-[11px] text-slate-600">
            <label class="flex items-center gap-1.5">
              <input
                type="checkbox"
                :checked="plugin.solo_window.always_on_top"
                @change="setAlwaysOnTop(plugin, ($event.target as HTMLInputElement).checked)"
              />
              窗口置顶
            </label>
            <label class="flex items-center gap-1.5">
              <input
                type="checkbox"
                :checked="plugin.solo_window.click_through"
                @change="setClickThrough(plugin, ($event.target as HTMLInputElement).checked)"
              />
              鼠标穿透（恢复可走托盘或此开关）
            </label>
            <label v-if="!plugin.is_weblet" class="flex items-center gap-1.5">
              <input
                type="checkbox"
                :checked="plugin.solo_window.frame"
                @change="setFrame(plugin, ($event.target as HTMLInputElement).checked)"
              />
              系统边框
            </label>
            <span v-else class="text-slate-500">Weblet 固定系统边框</span>
            <label class="flex items-center gap-1.5">
              <input
                type="checkbox"
                :checked="plugin.devtools_open"
                @change="toggleDevtools(plugin, ($event.target as HTMLInputElement).checked)"
              />
              开发者调试
            </label>
          </div>
          <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
            <label class="flex flex-1 items-center gap-2 text-[11px] text-slate-600">
              <span class="shrink-0">背景透明度</span>
              <input
                type="range"
                min="10"
                max="100"
                step="1"
                class="min-w-32 flex-1"
                :value="opacityPercent(plugin)"
                @input="onOpacityInput(plugin, $event)"
              />
              <span class="w-10 shrink-0 text-right tabular-nums"
                >{{ opacityPercent(plugin) }}%</span
              >
            </label>
            <div class="flex items-center gap-2 text-[11px] text-slate-600">
              <span>背景颜色</span>
              <input
                type="color"
                class="h-6 w-8 cursor-pointer rounded border border-slate-300 bg-white p-0.5"
                :value="plugin.solo_window.background_color ?? '#ffffff'"
                @input="onBackgroundColorInput(plugin, $event)"
              />
              <span class="w-20 font-mono text-[10px] text-slate-500">{{
                backgroundText(plugin)
              }}</span>
              <button
                type="button"
                class="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-600 hover:border-sky-500 disabled:cursor-not-allowed disabled:opacity-40"
                :disabled="plugin.solo_window.background_color === null"
                @click="clearBackgroundColor(plugin)"
              >
                默认背景
              </button>
            </div>
          </div>
        </div>
        <p v-else-if="plugin.mode === 'dock'" class="text-[11px] text-slate-400">
          主窗停靠形态没有独立窗口外观设置；弹出为独立小窗后可调置顶、透明度、背景色、穿透与调试开关。
        </p>
      </div>
    </div>
  </section>
</template>
