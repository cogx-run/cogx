<script setup lang="ts">
// CogX 工坊 → 挂载源：选择本地目录登记、扫描、重扫与移除。

import { onMounted, ref } from "vue";
import type { MountSourceView } from "@shared/types/MountSourceView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import { formatTime } from "@src/ui/format";

const store = useControlStore();
const { api } = store.client;

const sources = ref<MountSourceView[]>([]);
const pathValue = ref("");
const notice = ref<string | null>(null);
const picking = ref(false);

async function loadSources(): Promise<void> {
  try {
    sources.value = await api.listMountSources();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function pickDirectory(): Promise<void> {
  picking.value = true;
  try {
    const selected = await api.pickDirectory("选择挂载源目录");
    if (selected !== null && selected.length > 0) {
      pathValue.value = selected;
      notice.value = null;
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    picking.value = false;
  }
}

async function register(): Promise<void> {
  if (pathValue.value.trim().length === 0) {
    notice.value = "请先点击“选择目录”选择本地目录";
    return;
  }
  try {
    const source = await api.registerMountSource(pathValue.value.trim());
    pathValue.value = "";
    await loadSources();
    notice.value = `已登记挂载源：${source.source_id}（扫描到 ${source.plugins.length} 个插件）`;
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function rescan(sourceId: string): Promise<void> {
  try {
    const updated = await api.rescanMountSource(sourceId);
    await loadSources();
    notice.value = `已重新扫描 ${sourceId}：${updated.plugins.length} 个插件`;
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function remove(source: MountSourceView): Promise<void> {
  if (
    !window.confirm(`确定移除挂载源“${source.path}”吗？只移除登记，不删除本地目录与工作区数据。`)
  ) {
    return;
  }
  try {
    await api.removeMountSource(source.source_id);
    await loadSources();
    notice.value = `已移除挂载源 ${source.source_id}`;
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

onMounted(() => {
  void loadSources();
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">挂载源</h2>
    <p class="text-xs text-slate-500">
      登记本地目录为挂载源：代码留在原地不复制，不合规目录直接忽略，CogX 不会写入挂载目录。
    </p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-wrap items-center gap-2">
      <input
        class="min-w-64 flex-1 rounded border border-slate-300 bg-slate-50 px-2 py-1 text-xs text-slate-700"
        readonly
        placeholder="点击“选择目录”选择本地文件夹"
        :value="pathValue"
      />
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:opacity-50"
        :disabled="picking"
        @click="pickDirectory"
      >
        {{ picking ? "等待选择…" : "选择目录" }}
      </button>
      <button
        type="button"
        class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="register"
      >
        登记挂载源
      </button>
    </div>
    <p v-if="sources.length === 0" class="text-xs text-slate-400">还没有登记的挂载源。</p>
    <div class="flex flex-col gap-2">
      <div
        v-for="source in sources"
        :key="source.source_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="truncate text-xs font-medium text-slate-800">{{ source.source_id }}</span>
            <span class="break-all text-[10px] text-slate-500">{{ source.path }}</span>
          </div>
          <span
            class="rounded px-1.5 py-0.5 text-[10px]"
            :class="
              source.available ? 'bg-emerald-100 text-emerald-700' : 'bg-rose-100 text-rose-700'
            "
          >
            {{ source.available ? "目录可用" : "目录不可用" }}
          </span>
        </div>
        <p class="text-[10px] text-slate-500">
          {{ source.plugins.length }} 个插件 · 更新 {{ formatTime(source.updated_at) }}
        </p>
        <div v-if="source.plugins.length > 0" class="flex flex-col gap-0.5">
          <span
            v-for="plugin in source.plugins"
            :key="plugin.plugin_name"
            class="text-[11px] text-slate-700"
          >
            {{ plugin.plugin_name }} · {{ plugin.title }} · v{{ plugin.version }}
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="rescan(source.source_id)"
          >
            重新扫描
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="remove(source)"
          >
            移除挂载源
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
