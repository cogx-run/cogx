<script setup lang="ts">
// 全局管理 → 工作区管理：登记、打开/关闭、随启动、重命名、注销、移动、重定位、排序与目录入口。

import { nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { errorMessage } from "@cogx/ui-api";
import WorkspaceListItem from "@src/control/pages/global/WorkspaceListItem.vue";
import WorkspaceRegisterForm from "@src/control/pages/global/WorkspaceRegisterForm.vue";

const { t } = useI18n();
const store = useControlStore();
const { workspaces, client } = store;
const { api } = client;

const pathValue = ref("");
const nameValue = ref("");
const openOnStartup = ref(false);
const picking = ref(false);
const registerForm = ref<InstanceType<typeof WorkspaceRegisterForm> | null>(null);
const dragIndex = ref<number | null>(null);
const { notice, setNotice } = usePageNotice();

async function pickDirectory(title: string): Promise<string | null> {
  picking.value = true;
  try {
    const result = await api.dialog.pick_directory({ title });
    const selected = result.path;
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
    const params: { path: string; name?: string; open_on_startup: boolean } = {
      path: pathValue.value.trim(),
      open_on_startup: openOnStartup.value,
    };
    if (name.length > 0) {
      params.name = name;
    }
    const created = await api.workspace.create(params);
    const workspace = created.workspace;
    await api.workspace.open({ workspace_id: workspace.workspace_id });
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
      await api.workspace.close({ workspace_id: workspace.workspace_id });
    } else {
      await api.workspace.open({ workspace_id: workspace.workspace_id });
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
    await api.workspace.set({ workspace_id: workspaceId, open_on_startup: next });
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
    const result = await api.workspace.set({ workspace_id: workspace.workspace_id, name: next });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeRenamed", { name: result.workspace.name }));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function unregisterWorkspace(workspace: WorkspaceView): Promise<void> {
  if (!window.confirm(t("globalWorkspaces.confirmUnregister", { name: workspace.name }))) {
    return;
  }
  try {
    await api.workspace.delete({ workspace_id: workspace.workspace_id });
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
    const result = await api.workspace.move({ workspace_id: workspace.workspace_id, path: target });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeMoved", { path: result.workspace.path }));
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
    await api.workspace.relocate({ workspace_id: workspace.workspace_id, path: target });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeRelocated"));
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

async function openWorkspaceDir(workspace: WorkspaceView): Promise<void> {
  try {
    await api.workspace.open_dir({ workspace_id: workspace.workspace_id });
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
    await api.workspace.reorder({ workspace_ids: ids });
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
    registerForm.value?.focusChoose();
  },
);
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
      <WorkspaceListItem
        v-for="(workspace, index) in workspaces"
        :key="workspace.workspace_id"
        :workspace="workspace"
        @enter="enterWorkspace(workspace.workspace_id)"
        @toggle-open="toggleOpen(workspace)"
        @open-dir="openWorkspaceDir(workspace)"
        @rename="renameWorkspace(workspace)"
        @move="moveWorkspace(workspace)"
        @relocate="relocateWorkspace(workspace)"
        @unregister="unregisterWorkspace(workspace)"
        @toggle-startup="toggleStartup(workspace.workspace_id, $event)"
        @drag-start="onDragStart(index)"
        @drop="onDrop(index)"
      />
    </div>
    <p class="text-[11px] text-slate-400">{{ t("globalWorkspaces.reorderHint") }}</p>
    <WorkspaceRegisterForm
      ref="registerForm"
      :path-value="pathValue"
      :name-value="nameValue"
      :open-on-startup="openOnStartup"
      :picking="picking"
      @update-name="nameValue = $event"
      @update-open-on-startup="openOnStartup = $event"
      @choose-dir="chooseDirectory"
      @register="register"
    />
  </section>
</template>
