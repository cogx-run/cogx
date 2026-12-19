<script setup lang="ts">
// 全局管理 → 工作区管理：登记工作区、打开/关闭、随 CogX 启动。

import { nextTick, onMounted, ref, watch } from "vue";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";

const store = useControlStore();
const { workspaces, client } = store;
const { api } = client;

const pathValue = ref("");
const nameValue = ref("");
const openOnStartup = ref(false);
const notice = ref<string | null>(null);
const picking = ref(false);
const chooseButton = ref<HTMLButtonElement | null>(null);

function setNotice(message: string | null): void {
  notice.value = message;
}

async function pickDirectory(): Promise<void> {
  picking.value = true;
  try {
    const selected = await api.pickDirectory("选择工作区目录");
    if (selected !== null && selected.length > 0) {
      pathValue.value = selected;
      setNotice(null);
    }
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    picking.value = false;
  }
}

async function register(): Promise<void> {
  if (pathValue.value.trim().length === 0) {
    setNotice("请先点击“选择目录”选择工作区文件夹");
    return;
  }
  try {
    const name = nameValue.value.trim();
    const workspace = await api.registerWorkspace(
      pathValue.value.trim(),
      name.length > 0 ? name : undefined,
      openOnStartup.value,
    );
    await api.openWorkspace(workspace.workspace_id);
    pathValue.value = "";
    nameValue.value = "";
    openOnStartup.value = false;
    await store.refreshWorkspaces(workspace.workspace_id);
    setNotice(`已登记并打开工作区：${workspace.name}（${workspace.workspace_id}）`);
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function toggleOpen(workspaceId: string, open: boolean): Promise<void> {
  try {
    if (open) {
      await api.closeWorkspace(workspaceId);
    } else {
      await api.openWorkspace(workspaceId);
    }
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(open ? "已关闭工作区" : "已打开工作区");
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function toggleStartup(workspaceId: string, next: boolean): Promise<void> {
  try {
    await api.setWorkspaceOpenOnStartup(workspaceId, next);
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(`随 CogX 启动已${next ? "开启" : "关闭"}`);
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

function enterWorkspace(workspaceId: string): void {
  store.openWorkspaceDomain(workspaceId, "prefs");
}

watch(
  () => store.focusWorkspaceAdd.value,
  async () => {
    await nextTick();
    chooseButton.value?.focus();
  },
);

onMounted(() => {
  void store.refreshWorkspaces(store.selectedWorkspaceId.value);
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">工作区管理</h2>
    <p class="text-xs text-slate-500">
      所有工作区都在这里登记与开关；登记后才会出现在全域切换器与“工作区”页中。
    </p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-col gap-2">
      <p v-if="workspaces.length === 0" class="text-xs text-slate-400">还没有登记的工作区。</p>
      <div
        v-for="workspace in workspaces"
        :key="workspace.workspace_id"
        class="flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <button
          type="button"
          class="min-w-0 text-left"
          @click="enterWorkspace(workspace.workspace_id)"
        >
          <div class="flex items-center gap-2">
            <span class="truncate text-xs font-medium text-slate-900">{{ workspace.name }}</span>
            <span
              class="rounded px-1.5 py-0.5 text-[10px]"
              :class="
                workspace.open ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
              "
            >
              {{ workspace.open ? "已打开" : "未打开" }}
            </span>
          </div>
          <p class="truncate text-[11px] text-slate-500">
            {{ workspace.workspace_id }} · {{ workspace.path }}
          </p>
        </button>
        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
            @click="toggleOpen(workspace.workspace_id, workspace.open)"
          >
            {{ workspace.open ? "关闭工作区" : "打开工作区" }}
          </button>
          <label class="flex items-center gap-1 text-[11px] text-slate-600">
            <input
              type="checkbox"
              :checked="workspace.open_on_startup"
              @change="
                toggleStartup(workspace.workspace_id, ($event.target as HTMLInputElement).checked)
              "
            />
            随 CogX 启动
          </label>
        </div>
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-2 border-t border-slate-200 pt-3">
      <input
        ref="chooseButton"
        class="min-w-64 flex-1 rounded border border-slate-300 bg-slate-50 px-2 py-1 text-xs text-slate-700"
        readonly
        placeholder="点击“选择目录”选择本地文件夹"
        :value="pathValue"
      />
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700 disabled:opacity-50"
        :disabled="picking"
        @click="pickDirectory"
      >
        {{ picking ? "等待选择…" : "选择目录" }}
      </button>
      <input
        v-model="nameValue"
        class="w-40 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
        placeholder="名称（可选）"
      />
      <label class="flex items-center gap-1.5 text-xs text-slate-600">
        <input v-model="openOnStartup" type="checkbox" />
        随 CogX 启动打开
      </label>
      <button
        type="button"
        class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="register"
      >
        登记并打开
      </button>
    </div>
  </section>
</template>
