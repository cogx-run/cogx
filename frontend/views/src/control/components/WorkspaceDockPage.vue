<script setup lang="ts">
// 工作区 → 程序坞：形态切换与独立排序设置。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { DockConfig } from "@shared/types/DockConfig";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetView } from "@shared/types/PresetView";
import { errorMessage } from "@src/api/error";
import { useControlStore } from "@src/control/context";
import { buildDockEntries, buildDockItemsAfterReorder, moveDockEntry } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { hashTextIconColor } from "@src/ui/icon";

const EMPTY_DOCK: DockConfig = { detached: false, edge: "left", items: [] };

const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, domain, activeMenu } = store;

const dock = ref<DockConfig>(EMPTY_DOCK);
const plugins = ref<PluginView[]>([]);
const presets = ref<PresetView[]>([]);
const notice = ref<string | null>(null);
const loading = ref(false);

const entries = computed(() => buildDockEntries(plugins.value, presets.value, dock.value.items));

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    dock.value = EMPTY_DOCK;
    plugins.value = [];
    presets.value = [];
    return;
  }
  loading.value = true;
  try {
    const [nextPlugins, nextPresets, nextDock] = await Promise.all([
      api.listPlugins(workspaceId),
      api.listPresets(workspaceId),
      api.getDock(workspaceId),
    ]);
    plugins.value = nextPlugins;
    presets.value = nextPresets;
    dock.value = nextDock;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function saveDock(next: DockConfig, message?: string): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  notice.value = null;
  try {
    await api.saveDock(workspaceId, next);
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function toggleDetached(): void {
  const next: DockConfig = {
    detached: !dock.value.detached,
    edge: dock.value.edge,
    items: dock.value.items,
  };
  void saveDock(next, next.detached ? "已拆成独立程序坞窗口" : "已停靠回工作区主窗");
}

function move(entry: DockEntry, delta: number): void {
  const reordered = moveDockEntry(entries.value, entry.key, delta);
  if (reordered === entries.value) {
    return;
  }
  const items = buildDockItemsAfterReorder(reordered, dock.value.items);
  void saveDock({ ...dock.value, items });
}

const listener = (event: string): void => {
  if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "dock") {
    void refresh();
  }
});

onMounted(() => {
  store.pushListeners.add(listener);
  void refresh();
});

onBeforeUnmount(() => {
  store.pushListeners.delete(listener);
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">程序坞</h2>
        <p class="text-xs text-slate-500">
          {{ selectedWorkspace?.name ?? "未选择工作区" }} ·
          显示已收藏且启用的插件（无论形态）与全部预设，排序独立于插件清单
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="refresh"
        >
          刷新
        </button>
        <button
          type="button"
          class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
          @click="toggleDetached"
        >
          {{ dock.detached ? "停靠回工作区主窗" : "拆成独立 Dock 窗口" }}
        </button>
      </div>
    </div>
    <p class="text-[11px] text-slate-500">
      当前形态：{{
        dock.detached ? "独立 dock.html 窗口" : "浮在工作区主窗内"
      }}（也可直接在主窗或独立程序坞上拖拽图标排序）
    </p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">正在加载…</p>
    <p v-else-if="entries.length === 0" class="text-xs text-slate-400">
      当前没有可显示在程序坞上的插件或分屏预设。
    </p>
    <div class="flex flex-col gap-1.5">
      <div
        v-for="(entry, index) in entries"
        :key="entry.key"
        class="flex items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 px-3 py-2"
      >
        <div class="flex min-w-0 items-center gap-2">
          <span
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded text-xs font-semibold text-white"
            :style="{ backgroundColor: hashTextIconColor(entry.title) }"
          >
            {{ entry.title.trim().charAt(0) || "?" }}
          </span>
          <div class="min-w-0">
            <p class="truncate text-xs font-medium text-slate-900">{{ entry.title }}</p>
            <p class="truncate text-[10px] text-slate-500">
              {{ entry.kind === "plugin" ? `插件 · ${entry.id}` : `分屏预设 · ${entry.id}` }}
            </p>
          </div>
        </div>
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-500 disabled:opacity-40"
            :disabled="index === 0"
            @click="move(entry, -1)"
          >
            上移
          </button>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-500 disabled:opacity-40"
            :disabled="index === entries.length - 1"
            @click="move(entry, 1)"
          >
            下移
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
