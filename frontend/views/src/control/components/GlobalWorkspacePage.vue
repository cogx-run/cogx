<script setup lang="ts">
// 全局管理 → 工作区管理：登记、打开/关闭、随启动、重命名、注销、移动、重定位、排序与目录入口。

import { nextTick, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@host-api/error";
import { formatTime } from "@src/ui/format";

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
const dragIndex = ref<number | null>(null);

function setNotice(message: string | null): void {
  notice.value = message;
}

async function pickDirectory(title: string): Promise<string | null> {
  picking.value = true;
  try {
    const selected = await api.dialog.pickDirectory(title);
    if (selected !== null && selected.length > 0) {
      setNotice(null);
      return selected;
    }
    return null;
  } catch (error) {
    setNotice(errorMessage(error));
    return null;
  } finally {
    picking.value = false;
  }
}

async function chooseDirectory(): Promise<void> {
  const selected = await pickDirectory(t("globalWorkspaces.pickDirTitle"));
  if (selected !== null) {
    pathValue.value = selected;
  }
}

async function register(): Promise<void> {
  if (pathValue.value.trim().length === 0) {
    setNotice(t("globalWorkspaces.noticeNoPath"));
    return;
  }
  try {
    const name = nameValue.value.trim();
    const workspace = await api.workspace.register(
      pathValue.value.trim(),
      name.length > 0 ? name : undefined,
      openOnStartup.value,
    );
    await api.workspace.open(workspace.workspace_id);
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

async function toggleOpen(workspace: WorkspaceView): Promise<void> {
  try {
    if (workspace.open) {
      await api.workspace.close(workspace.workspace_id);
    } else {
      await api.workspace.open(workspace.workspace_id);
    }
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(
      t(workspace.open ? "globalWorkspaces.noticeClosed" : "globalWorkspaces.noticeOpened"),
    );
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function toggleStartup(workspaceId: string, next: boolean): Promise<void> {
  try {
    await api.workspace.update(workspaceId, { open_on_startup: next });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t(next ? "globalWorkspaces.noticeStartupOn" : "globalWorkspaces.noticeStartupOff"));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function renameWorkspace(workspace: WorkspaceView): Promise<void> {
  const next = window.prompt(t("globalWorkspaces.renamePrompt"), workspace.name);
  if (next === null) {
    return;
  }
  try {
    const updated = await api.workspace.update(workspace.workspace_id, { name: next });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeRenamed", { name: updated.name }));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function unregisterWorkspace(workspace: WorkspaceView): Promise<void> {
  if (!window.confirm(t("globalWorkspaces.confirmUnregister", { name: workspace.name }))) {
    return;
  }
  try {
    await api.workspace.unregister(workspace.workspace_id);
    await store.refreshWorkspaces(null);
    setNotice(t("globalWorkspaces.noticeUnregistered", { name: workspace.name }));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function moveWorkspace(workspace: WorkspaceView): Promise<void> {
  const target = await pickDirectory(t("globalWorkspaces.movePickTitle"));
  if (target === null) {
    return;
  }
  try {
    const updated = await api.workspace.move(workspace.workspace_id, target);
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeMoved", { path: updated.path }));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function relocateWorkspace(workspace: WorkspaceView): Promise<void> {
  const target = await pickDirectory(t("globalWorkspaces.relocatePickTitle"));
  if (target === null) {
    return;
  }
  try {
    await api.workspace.relocate(workspace.workspace_id, target);
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeRelocated"));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function openWorkspaceDir(workspace: WorkspaceView): Promise<void> {
  try {
    await api.workspace.openDir(workspace.workspace_id);
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

function onDragStart(index: number): void {
  dragIndex.value = index;
}

// 拖拽卡片调整顺序：列表顺序即启动顺序，第一项为默认工作区。
async function onDrop(targetIndex: number): Promise<void> {
  const sourceIndex = dragIndex.value;
  dragIndex.value = null;
  if (sourceIndex === null || sourceIndex === targetIndex) {
    return;
  }
  const ids = workspaces.value.map((item) => item.workspace_id);
  const moved = ids[sourceIndex];
  if (moved === undefined) {
    return;
  }
  ids.splice(sourceIndex, 1);
  ids.splice(targetIndex, 0, moved);
  try {
    await api.workspace.reorder(ids);
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeReordered"));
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
        v-for="(workspace, index) in workspaces"
        :key="workspace.workspace_id"
        class="flex flex-wrap items-center justify-between gap-2 rounded border bg-slate-50/70 p-3"
        :class="workspace.missing ? 'border-rose-300 bg-rose-50/40' : 'border-slate-200'"
        draggable="true"
        :style="{ borderLeftWidth: '4px', borderLeftColor: workspace.theme_color }"
        @dragstart="onDragStart(index)"
        @dragover.prevent
        @drop="onDrop(index)"
      >
        <button
          type="button"
          class="min-w-0 text-left"
          @click="enterWorkspace(workspace.workspace_id)"
        >
          <div class="flex flex-wrap items-center gap-2">
            <span
              class="inline-block h-2.5 w-2.5 shrink-0 rounded-full"
              :style="{ backgroundColor: workspace.theme_color }"
            ></span>
            <span class="truncate text-xs font-medium text-slate-900">{{ workspace.name }}</span>
            <span
              class="rounded px-1.5 py-0.5 text-[10px]"
              :class="
                workspace.open ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
              "
            >
              {{ workspace.open ? t("globalWorkspaces.open") : t("globalWorkspaces.closed") }}
            </span>
            <span
              v-if="workspace.missing"
              class="rounded bg-rose-100 px-1.5 py-0.5 text-[10px] text-rose-700"
            >
              {{ t("globalWorkspaces.missingTag") }}
            </span>
          </div>
          <p class="truncate text-[11px] text-slate-500">
            {{ workspace.workspace_id }} · {{ workspace.path }}
          </p>
          <p class="truncate text-[11px] text-slate-500">
            {{
              t("globalWorkspaces.metaLine", {
                time: formatTime(workspace.last_opened_at),
                count: workspace.plugin_count,
              })
            }}
          </p>
          <p
            class="truncate text-[11px] text-slate-500"
            :title="workspace.plugin_titles.join(t('common.listSeparator'))"
          >
            {{
              workspace.plugin_titles.length > 0
                ? t("globalWorkspaces.pluginsList", {
                    names: workspace.plugin_titles.join(t("common.listSeparator")),
                  })
                : t("globalWorkspaces.emptyPlugins")
            }}
          </p>
        </button>
        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
            @click="toggleOpen(workspace)"
          >
            {{
              workspace.open ? t("globalWorkspaces.closeAction") : t("globalWorkspaces.openAction")
            }}
          </button>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
            :disabled="workspace.missing"
            @click="openWorkspaceDir(workspace)"
          >
            {{ t("globalWorkspaces.openDirAction") }}
          </button>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
            @click="renameWorkspace(workspace)"
          >
            {{ t("globalWorkspaces.renameAction") }}
          </button>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
            @click="moveWorkspace(workspace)"
          >
            {{ t("globalWorkspaces.moveAction") }}
          </button>
          <button
            v-if="workspace.missing"
            type="button"
            class="rounded border border-amber-300 bg-white px-2 py-1 text-xs text-amber-700 hover:border-amber-500"
            @click="relocateWorkspace(workspace)"
          >
            {{ t("globalWorkspaces.relocateAction") }}
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="unregisterWorkspace(workspace)"
          >
            {{ t("globalWorkspaces.unregisterAction") }}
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
    <p class="text-[11px] text-slate-400">{{ t("globalWorkspaces.reorderHint") }}</p>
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
        @click="chooseDirectory"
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
