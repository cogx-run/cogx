<script setup lang="ts">
// 工作区 → 运行中的插件：只列出运行实例，可关闭单个插件或禁用插件。

import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { PluginView } from "@shared/types/PluginView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";

const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, domain, activeMenu } = store;

const plugins = ref<PluginView[]>([]);
const notice = ref<string | null>(null);
const loading = ref(false);

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    plugins.value = [];
    return;
  }
  loading.value = true;
  try {
    plugins.value = await api.listPlugins(workspaceId);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function closePlugin(plugin: PluginView): Promise<void> {
  if (selectedWorkspaceId.value === null) {
    return;
  }
  try {
    await api.closePlugin(selectedWorkspaceId.value, plugin.plugin_id);
    notice.value = `已关闭插件 ${plugin.title}`;
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function disablePlugin(plugin: PluginView): Promise<void> {
  if (selectedWorkspaceId.value === null) {
    return;
  }
  try {
    await api.setPluginEnabled(selectedWorkspaceId.value, plugin.plugin_id, false);
    notice.value = `已禁用插件 ${plugin.title}`;
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

const listener = (event: string): void => {
  if (event === "plugins-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "running") {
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
    <h2 class="text-sm font-semibold text-slate-900">运行中的插件</h2>
    <p class="text-xs text-slate-500">
      只列正在运行的实例。关闭 Dock 插件只会卸载 iframe，不会关闭工作区主窗或分屏预设窗。
    </p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">正在加载…</p>
    <p
      v-else-if="plugins.filter((item) => item.running).length === 0"
      class="text-xs text-slate-400"
    >
      当前没有运行中的插件。
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="plugin in plugins.filter((item) => item.running)"
        :key="plugin.plugin_id"
        class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="min-w-0">
          <p class="truncate text-xs font-medium text-slate-900">{{ plugin.title }}</p>
          <p class="truncate text-[11px] text-slate-500">
            {{ plugin.plugin_id }} · 默认形态 {{ plugin.default_mode }} · 状态
            {{ plugin.state ?? "运行中" }}
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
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
    </div>
  </section>
</template>
