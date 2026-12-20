<script setup lang="ts">
// 全域切换器：下拉选择全局管理、CogX 工坊、已添加工作区或添加新工作区。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";

const { t } = useI18n();
const store = useControlStore();
const { domain, selectedWorkspaceId, workspaces } = store;
const open = ref(false);
const root = ref<HTMLElement | null>(null);

const currentLabel = computed(() => {
  if (domain.value === "global") {
    return t("switcher.global");
  }
  if (domain.value === "workshop") {
    return t("switcher.workshop");
  }
  for (const workspace of workspaces.value) {
    if (workspace.workspace_id === selectedWorkspaceId.value) {
      return t("switcher.workspaceItem", {
        name: workspace.name,
        id: workspace.workspace_id,
      });
    }
  }
  return t("switcher.workspaceFallback");
});

function chooseGlobal(): void {
  open.value = false;
  store.switchDomain("global", null, "workspaces");
}

function chooseWorkshop(): void {
  open.value = false;
  store.switchDomain("workshop", null, "mount");
}

function chooseWorkspace(workspaceId: string): void {
  open.value = false;
  store.openWorkspaceDomain(workspaceId, "prefs");
}

function chooseAddWorkspace(): void {
  open.value = false;
  store.addWorkspace();
}

function onDocumentClick(event: MouseEvent): void {
  if (root.value !== null && !root.value.contains(event.target as Node)) {
    open.value = false;
  }
}

onMounted(() => {
  document.addEventListener("click", onDocumentClick);
});

onBeforeUnmount(() => {
  document.removeEventListener("click", onDocumentClick);
});
</script>

<template>
  <div ref="root" class="relative">
    <button
      type="button"
      class="flex min-w-52 items-center justify-between gap-3 rounded border border-slate-300 bg-white px-3 py-1.5 text-xs text-slate-800 hover:border-sky-400"
      @click="open = !open"
    >
      <span class="truncate">{{ currentLabel }}</span>
      <span class="text-[10px] text-slate-400">▼</span>
    </button>
    <div
      v-if="open"
      class="absolute left-0 top-full z-30 mt-1 flex w-72 flex-col gap-1 rounded-lg border border-slate-200 bg-white p-2 shadow-lg"
    >
      <button
        type="button"
        class="rounded px-2 py-1.5 text-left text-xs hover:bg-slate-100"
        :class="domain === 'global' ? 'bg-sky-50 text-sky-700' : 'text-slate-700'"
        @click="chooseGlobal"
      >
        {{ t("switcher.global") }}
      </button>
      <button
        type="button"
        class="rounded px-2 py-1.5 text-left text-xs hover:bg-slate-100"
        :class="domain === 'workshop' ? 'bg-sky-50 text-sky-700' : 'text-slate-700'"
        @click="chooseWorkshop"
      >
        {{ t("switcher.workshop") }}
      </button>
      <div class="my-1 border-t border-slate-200"></div>
      <p class="px-2 text-[10px] text-slate-400">{{ t("switcher.workspacesTitle") }}</p>
      <p v-if="workspaces.length === 0" class="px-2 py-1 text-[11px] text-slate-400">
        {{ t("switcher.noWorkspaces") }}
      </p>
      <button
        v-for="workspace in workspaces"
        :key="workspace.workspace_id"
        type="button"
        class="flex items-center justify-between gap-2 rounded px-2 py-1.5 text-left text-xs hover:bg-slate-100"
        :class="
          domain === 'workspace' && selectedWorkspaceId === workspace.workspace_id
            ? 'bg-sky-50 text-sky-700'
            : 'text-slate-700'
        "
        @click="chooseWorkspace(workspace.workspace_id)"
      >
        <span class="truncate">{{ workspace.name }}</span>
        <span class="shrink-0 text-[10px] text-slate-400">{{ workspace.workspace_id }}</span>
      </button>
      <div class="my-1 border-t border-slate-200"></div>
      <button
        type="button"
        class="rounded px-2 py-1.5 text-left text-xs font-medium text-sky-700 hover:bg-sky-50"
        @click="chooseAddWorkspace"
      >
        {{ t("switcher.addWorkspace") }}
      </button>
    </div>
  </div>
</template>
