<script setup lang="ts">
// 全局管理 → 全局日志：筛选、分页加载、导出与按日期清理。

import { onMounted, ref, watch } from "vue";
import type { LogEntryView } from "@shared/types/LogEntryView";
import type { LogFilterParams } from "@src/api/host-types";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import { basename, formatBytes } from "@src/ui/format";

const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const logType = ref("");
const levels = ref<string[]>([]);
const workspaceId = ref("");
const pluginId = ref("");
const entries = ref<LogEntryView[]>([]);
const hasMore = ref(false);
const loading = ref(false);
const showFullPath = ref(false);
const fromDate = ref("");
const toDate = ref("");
const notice = ref<string | null>(null);
const exportInfo = ref<string | null>(null);
const cleanupInfo = ref<string | null>(null);
const listEl = ref<HTMLElement | null>(null);

function levelClass(level: string): string {
  const lowered = level.toLowerCase();
  if (lowered === "error") {
    return "bg-rose-100 text-rose-700";
  }
  if (lowered === "warn" || lowered === "warning") {
    return "bg-amber-100 text-amber-700";
  }
  return "bg-sky-100 text-sky-700";
}

function logTypeText(value: string): string {
  if (value === "startup") {
    return "启动";
  }
  if (value === "usage") {
    return "占用";
  }
  return "系统";
}

// 启动日志阶段名展示为中文；未知阶段保留原名。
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

function currentFilter(): LogFilterParams {
  const filter: LogFilterParams = {};
  if (logType.value.length > 0) {
    filter.log_type = logType.value;
  }
  if (levels.value.length > 0) {
    filter.levels = [...levels.value];
  }
  if (workspaceId.value.length > 0) {
    filter.workspace_id = workspaceId.value;
  }
  if (pluginId.value.trim().length > 0) {
    filter.plugin_id = pluginId.value.trim();
  }
  return filter;
}

async function loadLogs(reset: boolean): Promise<void> {
  if (loading.value) {
    return;
  }
  loading.value = true;
  if (reset) {
    notice.value = null;
    exportInfo.value = null;
    cleanupInfo.value = null;
  }
  try {
    const offset = reset ? 0 : entries.value.length;
    const result = await api.queryLogs({ ...currentFilter(), offset, limit: 200 });
    entries.value = reset ? result.entries : entries.value.concat(result.entries);
    hasMore.value = result.has_more;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function exportLogs(): Promise<void> {
  try {
    const result = await api.exportLogs(currentFilter());
    const displayPath = showFullPath.value ? result.path : basename(result.path);
    exportInfo.value = `已导出 ${result.count} 条（${formatBytes(result.bytes)}）：${displayPath}`;
    notice.value = null;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function cleanupLogs(): Promise<void> {
  if (fromDate.value.length === 0 && toDate.value.length === 0) {
    notice.value = "请至少选择起始日期或结束日期";
    return;
  }
  if (!window.confirm("确定清理所选日期范围内的日志吗？此操作不可恢复。")) {
    return;
  }
  try {
    const params: { log_type?: string; from_date?: string; to_date?: string } = {};
    if (logType.value.length > 0) {
      params.log_type = logType.value;
    }
    if (fromDate.value.length > 0) {
      params.from_date = fromDate.value;
    }
    if (toDate.value.length > 0) {
      params.to_date = toDate.value;
    }
    const result = await api.cleanupLogs(params);
    cleanupInfo.value = `已删除 ${result.deleted_files} 个日志文件，释放 ${formatBytes(result.freed_bytes)}`;
    await loadLogs(true);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function openPermissionWorkspace(workspaceId: string | null): void {
  if (workspaceId === null) {
    return;
  }
  store.openWorkspaceDomain(workspaceId, "plugins");
}

async function disablePlugin(
  targetWorkspaceId: string | null,
  targetPluginId: string | null,
): Promise<void> {
  if (targetWorkspaceId === null || targetPluginId === null) {
    return;
  }
  if (!window.confirm(`确定禁用插件 ${targetPluginId} 吗？将关闭其运行中的实例。`)) {
    return;
  }
  try {
    await api.setPluginEnabled(targetWorkspaceId, targetPluginId, false);
    notice.value = `已禁用插件 ${targetPluginId}`;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function toggleLevel(value: string, checked: boolean): void {
  const next = levels.value.filter((item) => item !== value);
  if (checked) {
    next.push(value);
  }
  levels.value = next;
}

watch(
  () => [store.domain.value, store.activeMenu.value] as const,
  ([domain, menu]) => {
    if (domain === "global" && menu === "logs") {
      void loadLogs(true);
    }
  },
);

onMounted(() => {
  void store.refreshWorkspaces(store.selectedWorkspaceId.value);
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">全局日志</h2>
    <p class="text-xs text-slate-500">
      按类型、级别、工作区、插件筛选；导出当前筛选结果；按日期范围清理。
    </p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="exportInfo !== null" class="text-xs text-emerald-600">{{ exportInfo }}</p>
    <p v-if="cleanupInfo !== null" class="text-xs text-emerald-600">{{ cleanupInfo }}</p>
    <div class="flex flex-wrap items-center gap-2 text-xs">
      <select v-model="logType" class="rounded border border-slate-300 bg-white px-2 py-1 text-xs">
        <option value="">全部类型</option>
        <option value="system">系统与审计</option>
        <option value="startup">启动耗时</option>
        <option value="usage">占用快照</option>
      </select>
      <label class="flex items-center gap-1 text-slate-700">
        <input
          type="checkbox"
          :checked="levels.includes('info')"
          @change="toggleLevel('info', ($event.target as HTMLInputElement).checked)"
        />
        Info
      </label>
      <label class="flex items-center gap-1 text-slate-700">
        <input
          type="checkbox"
          :checked="levels.includes('warn')"
          @change="toggleLevel('warn', ($event.target as HTMLInputElement).checked)"
        />
        Warn
      </label>
      <label class="flex items-center gap-1 text-slate-700">
        <input
          type="checkbox"
          :checked="levels.includes('error')"
          @change="toggleLevel('error', ($event.target as HTMLInputElement).checked)"
        />
        Error
      </label>
      <select
        v-model="workspaceId"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      >
        <option value="">全部工作区</option>
        <option v-for="item in workspaces" :key="item.workspace_id" :value="item.workspace_id">
          {{ item.name }}（{{ item.workspace_id }}）
        </option>
      </select>
      <input
        v-model="pluginId"
        class="w-44 rounded border border-slate-300 bg-white px-2 py-1 text-xs"
        placeholder="插件标识（如 local.alpha）"
      />
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <button
        type="button"
        class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="loadLogs(true)"
      >
        查询
      </button>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="exportLogs"
      >
        导出当前筛选结果
      </button>
      <label class="flex items-center gap-1 text-xs text-slate-600">
        <input v-model="showFullPath" type="checkbox" />
        显示导出文件完整路径
      </label>
      <input
        v-model="fromDate"
        type="date"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      />
      <span class="text-xs text-slate-500">至</span>
      <input
        v-model="toDate"
        type="date"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      />
      <button
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="cleanupLogs"
      >
        清理日期范围内日志
      </button>
    </div>
    <div ref="listEl" class="flex max-h-[520px] flex-col gap-2 overflow-y-auto pr-1">
      <p v-if="entries.length === 0" class="py-4 text-center text-xs text-slate-400">
        {{ loading ? "正在加载…" : "没有匹配的日志记录" }}
      </p>
      <div
        v-for="(entry, index) in entries"
        :key="`${entry.time}-${index}`"
        class="flex flex-col gap-1 rounded border border-slate-200 bg-slate-50/70 px-3 py-2"
      >
        <div class="flex flex-wrap items-center gap-2 text-[11px]">
          <span class="text-slate-500">{{ entry.time }}</span>
          <span class="rounded px-1.5 py-0.5 text-[10px]" :class="levelClass(entry.level)">
            {{ entry.level.toUpperCase() }}
          </span>
          <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600">
            {{ logTypeText(entry.log_type) }}
          </span>
          <span v-if="entry.event" class="font-medium text-slate-800">{{
            entry.log_type === "startup" ? phaseText(entry.event) : entry.event
          }}</span>
          <span v-if="entry.result" class="text-slate-600">{{ entry.result }}</span>
          <span v-if="entry.elapsed_ms !== null" class="text-slate-500"
            >{{ entry.elapsed_ms }} ms</span
          >
          <span v-if="entry.workspace_id || entry.plugin_id" class="text-slate-500">
            {{ [entry.workspace_id ?? "", entry.plugin_id ?? ""].filter(Boolean).join(" · ") }}
          </span>
          <button
            v-if="entry.result === 'PERMISSION_DENIED' && entry.workspace_id"
            type="button"
            class="ml-auto rounded border border-sky-300 px-1.5 py-0.5 text-[10px] text-sky-700 hover:bg-sky-50"
            @click="openPermissionWorkspace(entry.workspace_id)"
          >
            前往授权管理
          </button>
          <button
            v-if="entry.event === 'plugin.rate_limit' && entry.workspace_id && entry.plugin_id"
            type="button"
            class="ml-auto rounded border border-rose-300 px-1.5 py-0.5 text-[10px] text-rose-600 hover:bg-rose-50"
            @click="disablePlugin(entry.workspace_id, entry.plugin_id)"
          >
            禁用该插件
          </button>
        </div>
        <p v-if="entry.message" class="break-all text-[11px] text-slate-600">{{ entry.message }}</p>
        <details class="text-[11px] text-slate-500">
          <summary class="cursor-pointer select-none">详情</summary>
          <pre class="mt-1 overflow-x-auto rounded bg-slate-100 p-2 text-[10px] text-slate-700">{{
            JSON.stringify(entry.raw, null, 2)
          }}</pre>
        </details>
      </div>
    </div>
    <div class="flex items-center justify-between gap-2">
      <span class="text-[11px] text-slate-500">
        已显示 {{ entries.length }} 条{{ hasMore ? "（还有更多）" : "" }}
      </span>
      <button
        v-if="hasMore"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        :disabled="loading"
        @click="loadLogs(false)"
      >
        加载更多
      </button>
    </div>
  </section>
</template>
