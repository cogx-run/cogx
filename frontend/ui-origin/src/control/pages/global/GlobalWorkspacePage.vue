<script setup lang="ts">
// 全局管理 → 工作区管理：登记、打开/关闭、随启动、重命名、注销、移动、重定位、排序与目录入口。

import { nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";
import WorkspaceListItem from "@src/control/pages/global/WorkspaceListItem.vue";
import WorkspaceRegisterForm from "@src/control/pages/global/WorkspaceRegisterForm.vue";

const { t } = useI18n();
const store = useControlStore();
const { workspaces, client } = store;
const { api } = client;

const pathValue = useDraft("workspaces.pathValue", "");
const nameValue = useDraft("workspaces.nameValue", "");
const openOnStartup = ref(false);
const picking = ref(false);
const busy = ref(false);
const registering = ref(false);
const registerForm = ref<InstanceType<typeof WorkspaceRegisterForm> | null>(null);
const dragIndex = ref<number | null>(null);
const pendingUnregister = ref<WorkspaceView | null>(null);
const renameTarget = ref<WorkspaceView | null>(null);
const renameValue = ref("");
const { setNotice } = usePageNotice();

async function pickDirectory(title: string): Promise<string | null> {
  if (picking.value) {
    return null;
  }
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
  if (busy.value || registering.value) {
    return;
  }
  if (pathValue.value.trim().length === 0) {
    setNotice(t("globalWorkspaces.noticeNoPath"));
    return;
  }
  busy.value = true;
  registering.value = true;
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
  } finally {
    busy.value = false;
    registering.value = false;
  }
}

async function toggleOpen(workspace: WorkspaceView): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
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
  } finally {
    busy.value = false;
  }
}

async function toggleStartup(workspaceId: string, next: boolean): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    await api.workspace.set({ workspace_id: workspaceId, open_on_startup: next });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t(next ? "globalWorkspaces.noticeStartupOn" : "globalWorkspaces.noticeStartupOff"));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

function renameWorkspace(workspace: WorkspaceView): void {
  renameTarget.value = workspace;
  renameValue.value = workspace.name;
}

async function confirmRename(): Promise<void> {
  const workspace = renameTarget.value;
  renameTarget.value = null;
  if (workspace === null || busy.value) {
    return;
  }
  busy.value = true;
  try {
    const result = await api.workspace.set({
      workspace_id: workspace.workspace_id,
      name: renameValue.value,
    });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeRenamed", { name: result.workspace.name }));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

function askUnregister(workspace: WorkspaceView): void {
  if (busy.value) {
    return;
  }
  pendingUnregister.value = workspace;
}

async function confirmUnregister(): Promise<void> {
  const workspace = pendingUnregister.value;
  pendingUnregister.value = null;
  if (workspace === null || busy.value) {
    return;
  }
  busy.value = true;
  try {
    await api.workspace.delete({ workspace_id: workspace.workspace_id });
    await store.refreshWorkspaces(null);
    setNotice(t("globalWorkspaces.noticeUnregistered", { name: workspace.name }));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

async function moveWorkspace(workspace: WorkspaceView): Promise<void> {
  if (busy.value) {
    return;
  }
  const target = await pickDirectory(t("globalWorkspaces.movePickTitle"));
  if (target === null) {
    return;
  }
  busy.value = true;
  try {
    const result = await api.workspace.move({ workspace_id: workspace.workspace_id, path: target });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeMoved", { path: result.workspace.path }));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

async function relocateWorkspace(workspace: WorkspaceView): Promise<void> {
  if (busy.value) {
    return;
  }
  const target = await pickDirectory(t("globalWorkspaces.relocatePickTitle"));
  if (target === null) {
    return;
  }
  busy.value = true;
  try {
    await api.workspace.relocate({ workspace_id: workspace.workspace_id, path: target });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeRelocated"));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

async function openWorkspaceDir(workspace: WorkspaceView): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    await api.workspace.open_dir({ workspace_id: workspace.workspace_id });
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

function onDragStart(index: number): void {
  if (busy.value) {
    return;
  }
  dragIndex.value = index;
}

// 拖拽卡片调整顺序：列表顺序即启动顺序，第一项为默认工作区。
async function onDrop(targetIndex: number): Promise<void> {
  const sourceIndex = dragIndex.value;
  dragIndex.value = null;
  if (sourceIndex === null || sourceIndex === targetIndex || busy.value) {
    return;
  }
  const ids = workspaces.value.map((item) => item.workspace_id);
  const moved = ids[sourceIndex];
  if (moved === undefined) {
    return;
  }
  ids.splice(sourceIndex, 1);
  ids.splice(targetIndex, 0, moved);
  busy.value = true;
  try {
    await api.workspace.reorder({ workspace_ids: ids });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    setNotice(t("globalWorkspaces.noticeReordered"));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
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
  <PageShell :title="t('globalWorkspaces.title')" :description="t('globalWorkspaces.desc')">
    <SectionCard>
      <EmptyState v-if="workspaces.length === 0" :title="t('globalWorkspaces.empty')" />
      <div v-else class="flex flex-col gap-2">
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
          @unregister="askUnregister(workspace)"
          @toggle-startup="toggleStartup(workspace.workspace_id, $event)"
          @drag-start="onDragStart(index)"
          @drop="onDrop(index)"
        />
      </div>
      <p class="text-xs text-muted-foreground">{{ t("globalWorkspaces.reorderHint") }}</p>
      <WorkspaceRegisterForm
        ref="registerForm"
        :path-value="pathValue"
        :name-value="nameValue"
        :open-on-startup="openOnStartup"
        :picking="picking"
        :busy="registering"
        @update-name="nameValue = $event"
        @update-open-on-startup="openOnStartup = $event"
        @choose-dir="chooseDirectory"
        @register="register"
      />
    </SectionCard>
    <Dialog
      :open="renameTarget !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            renameTarget = null;
          }
        }
      "
    >
      <DialogContent class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("globalWorkspaces.renameAction") }}</DialogTitle>
          <DialogDescription>{{ t("globalWorkspaces.renamePrompt") }}</DialogDescription>
        </DialogHeader>
        <Input v-model="renameValue" @keyup.enter="confirmRename" />
        <DialogFooter class="gap-2">
          <Button variant="outline" @click="renameTarget = null">{{ t("common.cancel") }}</Button>
          <Button @click="confirmRename">{{ t("common.save") }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <ConfirmDialog
      :open="pendingUnregister !== null"
      :title="t('globalWorkspaces.unregisterAction')"
      :description="
        pendingUnregister !== null
          ? t('globalWorkspaces.confirmUnregister', { name: pendingUnregister.name })
          : ''
      "
      :confirm-text="t('globalWorkspaces.unregisterAction')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingUnregister = null;
          }
        }
      "
      @confirm="confirmUnregister"
    />
  </PageShell>
</template>
