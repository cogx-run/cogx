<script setup lang="ts">
// 全局管理 → 工作区管理：登记工作区、打开/关闭、随 CogX 启动。

import { nextTick, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";

const { t } = useI18n();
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
    const selected = await api.pickDirectory(t("globalWorkspaces.pickDirTitle"));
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
    setNotice(t("globalWorkspaces.noticeNoPath"));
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
    setNotice(
      t("globalWorkspaces.noticeRegistered", {
        name: workspace.name,
        id: workspace.workspace_id,
      }),
    );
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
    setNotice(t(open ? "globalWorkspaces.noticeClosed" : "globalWorkspaces.noticeOpened"));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function toggleStartup(workspaceId: string, next: boolean): Promise<void> {
  try {
    await api.setWorkspaceOpenOnStartup(workspaceId, next);
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t(next ? "globalWorkspaces.noticeStartupOn" : "globalWorkspaces.noticeStartupOff"));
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
    <h2 class="text-sm font-semibold text-slate-900">{{ t("globalWorkspaces.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("globalWorkspaces.desc") }}</p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-col gap-2">
      <p v-if="workspaces.length === 0" class="text-xs text-slate-400">
        {{ t("globalWorkspaces.empty") }}
      </p>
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
              {{ workspace.open ? t("globalWorkspaces.open") : t("globalWorkspaces.closed") }}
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
            {{
              workspace.open ? t("globalWorkspaces.closeAction") : t("globalWorkspaces.openAction")
            }}
          </button>
          <label class="flex items-center gap-1 text-[11px] text-slate-600">
            <input
              type="checkbox"
              :checked="workspace.open_on_startup"
              @change="
                toggleStartup(workspace.workspace_id, ($event.target as HTMLInputElement).checked)
              "
            />
            {{ t("globalWorkspaces.startupLabel") }}
          </label>
        </div>
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-2 border-t border-slate-200 pt-3">
      <input
        ref="chooseButton"
        class="min-w-64 flex-1 rounded border border-slate-300 bg-slate-50 px-2 py-1 text-xs text-slate-700"
        readonly
        :placeholder="t('globalWorkspaces.pathPlaceholder')"
        :value="pathValue"
      />
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700 disabled:opacity-50"
        :disabled="picking"
        @click="pickDirectory"
      >
        {{ picking ? t("globalWorkspaces.choosing") : t("globalWorkspaces.chooseDir") }}
      </button>
      <input
        v-model="nameValue"
        class="w-40 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
        :placeholder="t('globalWorkspaces.namePlaceholder')"
      />
      <label class="flex items-center gap-1.5 text-xs text-slate-600">
        <input v-model="openOnStartup" type="checkbox" />
        {{ t("globalWorkspaces.openOnStartup") }}
      </label>
      <button
        type="button"
        class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="register"
      >
        {{ t("globalWorkspaces.registerAction") }}
      </button>
    </div>
  </section>
</template>
