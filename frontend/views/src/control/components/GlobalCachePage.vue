<script setup lang="ts">
// 全局管理 → 缓存管理：导入会话状态、二次导入、按会话清理与清空缓存。

import { computed, onMounted, ref, watch } from "vue";
import type { CacheReportView } from "@shared/types/CacheReportView";
import type { ImportSessionView } from "@shared/types/ImportSessionView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import { formatBytes, formatTime } from "@src/ui/format";

const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;

const report = ref<CacheReportView | null>(null);
const notice = ref<string | null>(null);
const targetWorkspaceId = ref("");

const openWorkspaces = computed(() => workspaces.value.filter((item) => item.open));

function sessionStatusText(status: string): string {
  switch (status) {
    case "uploading":
      return "上传中";
    case "uploaded":
      return "等待解压";
    case "extracting":
      return "解压中";
    case "extracted":
      return "待导入";
    case "interrupted":
      return "上传被中断";
    case "failed":
      return "准备失败";
    case "imported":
      return "已导入";
    case "import_failed":
      return "导入失败";
    case "corrupted":
      return "会话记录损坏";
    default:
      return status;
  }
}

function canReimport(session: ImportSessionView): boolean {
  return (
    session.status === "imported" ||
    session.status === "extracted" ||
    session.status === "import_failed" ||
    session.status === "uploaded"
  );
}

async function loadCache(): Promise<void> {
  try {
    report.value = await api.listCache();
    notice.value = null;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function reimport(session: ImportSessionView): Promise<void> {
  if (targetWorkspaceId.value.length === 0) {
    notice.value = "请先登记并打开一个目标工作区，再二次导入";
    return;
  }
  try {
    await api.prepareStaging(session.staging_id);
    const outcomes = await api.importStaging(targetWorkspaceId.value, [session.staging_id]);
    const outcome = outcomes[0];
    if (outcome === undefined || !outcome.ok) {
      notice.value = outcome?.error_message ?? "导入失败";
      return;
    }
    const names = outcome.plugins.map((item) => item.plugin_name);
    notice.value = `已导入到 ${targetWorkspaceId.value}：${names.join("、")}`;
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function cleanSession(session: ImportSessionView): Promise<void> {
  if (
    !window.confirm(
      `确定删除导入会话“${session.source_name}”吗？将释放 ${formatBytes(session.dir_bytes)}。`,
    )
  ) {
    return;
  }
  try {
    const result = await api.cleanCache([session.staging_id], false);
    notice.value = `已清理会话，释放 ${formatBytes(result.freed_bytes)}`;
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function clearAll(): Promise<void> {
  if (report.value === null) {
    await loadCache();
  }
  const total = report.value === null ? 0 : report.value.total_bytes;
  if (!window.confirm(`确定清空全部缓存吗？将释放 ${formatBytes(total)}；已导入的插件不受影响。`)) {
    return;
  }
  try {
    const result = await api.cleanCache([], true);
    notice.value = `已清空缓存，释放 ${formatBytes(result.freed_bytes)}`;
    await loadCache();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

watch(openWorkspaces, (list) => {
  if (!list.some((item) => item.workspace_id === targetWorkspaceId.value)) {
    targetWorkspaceId.value = list[0]?.workspace_id ?? "";
  }
});

onMounted(() => {
  targetWorkspaceId.value = openWorkspaces.value[0]?.workspace_id ?? "";
  void loadCache();
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">缓存管理</h2>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex min-w-0 flex-col gap-0.5">
        <span v-if="report !== null" class="text-xs font-medium text-slate-800">
          缓存总计 {{ formatBytes(report.total_bytes) }} · {{ report.sessions.length }} 个导入会话
        </span>
        <span v-else class="text-xs text-slate-500">尚未读取缓存占用</span>
        <span v-if="report !== null" class="break-all text-[11px] text-slate-500">{{
          report.cache_root
        }}</span>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <select
          v-model="targetWorkspaceId"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
        >
          <option v-if="openWorkspaces.length === 0" value="">无已打开工作区</option>
          <option
            v-for="item in openWorkspaces"
            :key="item.workspace_id"
            :value="item.workspace_id"
          >
            导入到 {{ item.name }}（{{ item.workspace_id }}）
          </option>
        </select>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="loadCache"
        >
          刷新缓存
        </button>
        <button
          type="button"
          class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
          @click="clearAll"
        >
          清空全部缓存
        </button>
      </div>
    </div>
    <p v-if="report !== null && report.sessions.length === 0" class="text-xs text-slate-400">
      缓存区里没有导入会话。
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="session in report?.sessions ?? []"
        :key="session.staging_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="truncate text-xs font-medium text-slate-800">{{
              session.source_name
            }}</span>
            <span class="text-[10px] text-slate-500">
              {{ session.kind }} · {{ session.staging_id }} · {{ formatBytes(session.dir_bytes) }} ·
              更新 {{ formatTime(session.updated_at) }}
            </span>
          </div>
          <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600">
            {{ sessionStatusText(session.status) }}
          </span>
        </div>
        <p v-if="session.error" class="break-all text-[11px] text-rose-600">{{ session.error }}</p>
        <div
          v-if="session.imports.length > 0"
          class="flex flex-col gap-0.5 text-[10px] text-slate-500"
        >
          <span>导入历史</span>
          <span v-for="(history, index) in session.imports" :key="index">
            {{ history.workspace_id }} · {{ formatTime(history.imported_at) }} ·
            {{ history.plugins.map((item) => item.plugin_name).join("、") }}
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-if="canReimport(session)"
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="reimport(session)"
          >
            {{ session.status === "imported" ? "二次导入" : "导入" }}
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="cleanSession(session)"
          >
            清理此会话
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
