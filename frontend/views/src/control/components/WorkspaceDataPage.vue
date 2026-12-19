<script setup lang="ts">
// 工作区 → 数据管理：占用指标、插件数据重置与残留数据清理。

import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { PluginDataView } from "@shared/types/PluginDataView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import { formatBytes, formatTime } from "@src/ui/format";

const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, domain, activeMenu } = store;

const dataReport = ref<WorkspaceDataView | null>(null);
const residualReport = ref<ResidualReportView | null>(null);
const notice = ref<string | null>(null);
const loading = ref(false);

function phaseText(phase: string): string {
  if (phase === "token_ready") {
    return "令牌就绪";
  }
  if (phase === "cogx_api_ready") {
    return "API 就绪";
  }
  if (phase === "page_ready") {
    return "页面就绪";
  }
  return phase;
}

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    dataReport.value = null;
    residualReport.value = null;
    return;
  }
  loading.value = true;
  try {
    const [report, residuals] = await Promise.all([
      api.getWorkspaceDataReport(workspaceId),
      api.listResiduals(workspaceId),
    ]);
    dataReport.value = report;
    residualReport.value = residuals;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<void>, message?: string): Promise<void> {
  notice.value = null;
  try {
    await operation();
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function resetPluginData(plugin: PluginDataView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (
    !window.confirm(`确定清空 ${plugin.title} 的数据吗？将删除 ${formatBytes(plugin.data_bytes)}。`)
  ) {
    return;
  }
  void run(async () => {
    const freed = await api.deletePluginStorage(workspaceId, plugin.plugin_id);
    notice.value = `已重置 ${plugin.title} 数据，释放 ${formatBytes(freed)}`;
  });
}

function resetConfig(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(`确定删除 ${pluginId} 的配置文件吗？`)) {
    return;
  }
  void run(async () => {
    const freed = await api.resetPluginConfig(workspaceId, pluginId);
    notice.value = `已重置配置，释放 ${formatBytes(freed)}`;
  });
}

function deleteStorage(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(`确定删除 ${pluginId} 的存储数据吗？`)) {
    return;
  }
  void run(async () => {
    const freed = await api.deletePluginStorage(workspaceId, pluginId);
    notice.value = `已删除数据，释放 ${formatBytes(freed)}`;
  });
}

function clearAuth(pluginId: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(`确定清除 ${pluginId} 的授权记录吗？`)) {
    return;
  }
  void run(async () => {
    const freed = await api.clearPluginAuth(workspaceId, pluginId);
    notice.value = `已清除授权，释放 ${formatBytes(freed)}`;
  });
}

function cleanupAll(): void {
  const workspaceId = selectedWorkspaceId.value;
  const report = residualReport.value;
  if (workspaceId === null || report === null || report.entries.length === 0) {
    return;
  }
  if (
    !window.confirm(
      `确定一键清理全部残留数据吗？将释放 ${formatBytes(report.total_bytes)}，涉及 ${report.entries.length} 个插件。`,
    )
  ) {
    return;
  }
  void run(async () => {
    const result = await api.cleanupResiduals(workspaceId);
    notice.value = `已清理 ${result.plugin_count} 个插件的残留，释放 ${formatBytes(result.freed_bytes)}`;
  });
}

const listener = (event: string): void => {
  if (event === "plugins-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "data") {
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
  <section class="flex flex-col gap-4 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">数据管理</h2>
        <p class="text-xs text-slate-500">
          占用、启动耗时、内存估算与残留数据清理；快照写入 usage 日志。
        </p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        :disabled="loading"
        @click="refresh"
      >
        {{ loading ? "采集中…" : "刷新指标" }}
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>

    <div
      class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
    >
      <div class="flex flex-col gap-0.5 text-xs text-slate-700">
        <span v-if="dataReport !== null" class="font-medium">
          代码占用 {{ formatBytes(dataReport.total_code_bytes) }} · 数据占用
          {{ formatBytes(dataReport.total_data_bytes) }} · {{ dataReport.plugins.length }} 个插件
        </span>
        <span v-else class="text-slate-500">暂无占用数据</span>
        <span v-if="dataReport !== null" class="text-[11px] text-slate-500">
          CogX 自身内存：{{
            dataReport.cogx_memory_bytes === null ? "—" : formatBytes(dataReport.cogx_memory_bytes)
          }}
          （仅界面展示，不落盘） · 采集于 {{ formatTime(dataReport.collected_at) }}
        </span>
      </div>
    </div>

    <p v-if="dataReport !== null && dataReport.plugins.length === 0" class="text-xs text-slate-400">
      该工作区没有可统计的插件。
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="plugin in dataReport?.plugins ?? []"
        :key="plugin.plugin_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="min-w-0">
            <p class="truncate text-xs font-medium text-slate-900">{{ plugin.title }}</p>
            <p class="truncate text-[10px] text-slate-500">{{ plugin.plugin_id }}</p>
          </div>
          <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600">
            配额 {{ formatBytes(plugin.quota_bytes) }}
          </span>
        </div>
        <div class="grid grid-cols-1 gap-1 text-[11px] text-slate-600 sm:grid-cols-2">
          <span>代码占用：{{ formatBytes(plugin.code_bytes) }}</span>
          <span>数据占用：{{ formatBytes(plugin.data_bytes) }}</span>
          <span>最近写入：{{ formatTime(plugin.last_write_at) }}</span>
          <span>
            内存估算：{{
              plugin.memory_bytes === null ? "—（本平台不提供）" : formatBytes(plugin.memory_bytes)
            }}
          </span>
        </div>
        <div v-if="plugin.startup_phases.length > 0" class="flex flex-wrap items-center gap-1">
          <span class="text-[10px] text-slate-500">最近启动：</span>
          <span
            v-for="phase in plugin.startup_phases"
            :key="phase.phase"
            class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-700"
          >
            {{ phaseText(phase.phase) }} {{ phase.elapsed_ms }} ms
          </span>
        </div>
        <p v-else class="text-[10px] text-slate-500">暂无启动耗时记录</p>
        <div>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="resetPluginData(plugin)"
          >
            重置数据
          </button>
        </div>
      </div>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 pt-3">
      <div>
        <h3 class="text-xs font-semibold text-slate-900">残留数据</h3>
        <p v-if="residualReport !== null" class="text-[11px] text-slate-500">
          待清理 {{ formatBytes(residualReport.total_bytes) }} ·
          {{ residualReport.entries.length }} 个插件
        </p>
      </div>
      <button
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50 disabled:opacity-50"
        :disabled="residualReport === null || residualReport.entries.length === 0"
        @click="cleanupAll"
      >
        一键清理全部残留
      </button>
    </div>
    <p
      v-if="residualReport !== null && residualReport.entries.length === 0"
      class="text-xs text-slate-400"
    >
      没有待清理的残留数据。
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="entry in residualReport?.entries ?? []"
        :key="entry.plugin_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs font-medium text-slate-900">{{ entry.plugin_id }}</span>
            <span
              v-if="!entry.has_code"
              class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
            >
              待安装插件
            </span>
            <span
              v-if="entry.has_storage"
              class="rounded bg-sky-100 px-1.5 py-0.5 text-[10px] text-sky-700"
            >
              插件数据
            </span>
            <span
              v-if="entry.has_auth"
              class="rounded bg-purple-100 px-1.5 py-0.5 text-[10px] text-purple-700"
            >
              授权记录
            </span>
            <span
              v-if="entry.has_config"
              class="rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] text-emerald-700"
            >
              配置文件
            </span>
            <span
              v-if="entry.has_backups"
              class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600"
            >
              备份
            </span>
          </div>
          <span class="text-[11px] text-slate-500"
            >残留合计 {{ formatBytes(entry.size_bytes) }}</span
          >
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-if="entry.has_config"
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="resetConfig(entry.plugin_id)"
          >
            重置配置
          </button>
          <button
            v-if="entry.has_storage"
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="deleteStorage(entry.plugin_id)"
          >
            删除数据
          </button>
          <button
            v-if="entry.has_auth"
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="clearAuth(entry.plugin_id)"
          >
            清除授权
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
