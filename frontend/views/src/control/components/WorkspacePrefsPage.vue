<script setup lang="ts">
// 工作区 → 工作区偏好：展示信息、打开/关闭工作区与随启动开关。

import { ref } from "vue";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";

const store = useControlStore();
const { api } = store.client;
const { selectedWorkspace, selectedWorkspaceId } = store;
const notice = ref<string | null>(null);

async function toggleOpen(): Promise<void> {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  try {
    if (workspace.open) {
      if (!window.confirm("关闭工作区会终止该工作区全部插件实例并关闭相关窗口，确定继续吗？")) {
        return;
      }
      await api.closeWorkspace(workspace.workspace_id);
    } else {
      await api.openWorkspace(workspace.workspace_id);
    }
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = workspace.open ? "已联动关闭工作区" : "已打开工作区";
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function toggleStartup(next: boolean): Promise<void> {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  try {
    await api.setWorkspaceOpenOnStartup(workspace.workspace_id, next);
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = `随 CogX 启动已${next ? "开启" : "关闭"}`;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function copyId(): Promise<void> {
  if (selectedWorkspaceId.value === null) {
    return;
  }
  try {
    await navigator.clipboard.writeText(selectedWorkspaceId.value);
    notice.value = "已复制短 ID";
  } catch (error) {
    notice.value = errorMessage(error);
  }
}
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">工作区偏好</h2>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <template v-if="selectedWorkspace !== null">
      <div class="flex flex-wrap items-center gap-2 text-xs text-slate-700">
        <span class="font-medium">{{ selectedWorkspace.name }}</span>
        <span class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px]">{{
          selectedWorkspace.workspace_id
        }}</span>
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="
            selectedWorkspace.open
              ? 'bg-emerald-100 text-emerald-700'
              : 'bg-slate-200 text-slate-600'
          "
        >
          {{ selectedWorkspace.open ? "运行中" : "未打开" }}
        </span>
      </div>
      <p class="break-all text-[11px] text-slate-500">{{ selectedWorkspace.path }}</p>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="toggleOpen"
        >
          {{ selectedWorkspace.open ? "关闭工作区（联动关闭插件）" : "打开工作区" }}
        </button>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="copyId"
        >
          复制短 ID
        </button>
        <label class="flex items-center gap-1.5 text-xs text-slate-600">
          <input
            type="checkbox"
            :checked="selectedWorkspace.open_on_startup"
            @change="toggleStartup(($event.target as HTMLInputElement).checked)"
          />
          随 CogX 启动
        </label>
      </div>
      <p class="text-[11px] text-slate-500">
        关闭主窗不等于关闭工作区；状态与运行实例在“运行中的插件”页管理。
      </p>
    </template>
    <p v-else class="text-xs text-slate-400">请先通过全域切换器选择工作区。</p>
  </section>
</template>
