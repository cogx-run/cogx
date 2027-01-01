<script setup lang="ts">
// 全局管理 → 工作区管理：顶部登记新工作区，下方列表提供打开/关闭、随启动、重命名、注销、移动、重定位与排序。

import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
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
const checking = ref(false);
const pathValid = ref(false);
const invalidReason = ref<string | null>(null);
const picking = ref(false);
const busy = ref(false);
const registering = ref(false);
const registerForm = ref<InstanceType<typeof WorkspaceRegisterForm> | null>(null);
const pendingUnregister = ref<WorkspaceView | null>(null);
const renameTarget = ref<WorkspaceView | null>(null);
const renameValue = ref("");
const { setNotice } = usePageNotice();
const choosePulse = ref(false);
let checkTimer: ReturnType<typeof setTimeout> | null = null;
let checkSeq = 0;
let choosePulseTimer: ReturnType<typeof setTimeout> | null = null;
let choosePulseFrame: number | null = null;

// 播放「选择目录」按钮闪烁提示：重置类名后重新加回以支持连续触发。
function playChoosePulse(): void {
  choosePulse.value = false;
  if (choosePulseTimer !== null) {
    clearTimeout(choosePulseTimer);
    choosePulseTimer = null;
  }
  if (choosePulseFrame !== null) {
    cancelAnimationFrame(choosePulseFrame);
    choosePulseFrame = null;
  }
  choosePulseFrame = requestAnimationFrame(() => {
    choosePulseFrame = null;
    choosePulse.value = true;
    choosePulseTimer = setTimeout(() => {
      choosePulse.value = false;
      choosePulseTimer = null;
    }, 1200);
  });
}

// 校验当前输入的目录是否可用于登记；输入为空时直接复位状态。
async function checkPath(): Promise<void> {
  const trimmed = pathValue.value.trim();
  const seq = ++checkSeq;
  if (trimmed.length === 0) {
    pathValid.value = false;
    invalidReason.value = null;
    checking.value = false;
    return;
  }
  checking.value = true;
  try {
    const result = await api.workspace.check_path({ path: trimmed });
    if (seq !== checkSeq) {
      return;
    }
    pathValid.value = result.valid;
    invalidReason.value = result.reason;
  } catch {
    if (seq !== checkSeq) {
      return;
    }
    pathValid.value = false;
    invalidReason.value = "not_found";
  } finally {
    if (seq === checkSeq) {
      checking.value = false;
    }
  }
}

// 输入变化后延迟校验，避免每次按键都请求宿主。
watch(pathValue, () => {
  if (checkTimer !== null) {
    clearTimeout(checkTimer);
  }
  checkTimer = setTimeout(() => {
    checkTimer = null;
    void checkPath();
  }, 250);
});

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
  if (busy.value || registering.value || !pathValid.value) {
    return;
  }
  busy.value = true;
  registering.value = true;
  try {
    const created = await api.workspace.create({ path: pathValue.value.trim() });
    const workspace = created;
    await api.workspace.open({ workspace_id: workspace.workspace_id });
    pathValue.value = "";
    pathValid.value = false;
    invalidReason.value = null;
    await store.refreshWorkspaces(workspace.workspace_id);
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
    registering.value = false;
  }
}

async function toggleOpen(workspace: WorkspaceView): Promise<void> {
  if (busy.value || workspace.missing) {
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
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

function renameWorkspace(workspace: WorkspaceView): void {
  if (workspace.missing) {
    return;
  }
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
    await api.workspace.update({
      workspace_id: workspace.workspace_id,
      name: renameValue.value,
    });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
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
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

async function moveWorkspace(workspace: WorkspaceView): Promise<void> {
  if (busy.value || workspace.missing) {
    return;
  }
  const target = await pickDirectory(t("globalWorkspaces.movePickTitle"));
  if (target === null) {
    return;
  }
  busy.value = true;
  try {
    await api.workspace.move({ workspace_id: workspace.workspace_id, path: target });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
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
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

async function openWorkspaceDir(workspace: WorkspaceView): Promise<void> {
  if (busy.value || workspace.missing) {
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

// 保存新的工作区顺序并刷新列表；控制中心标题栏标签同步跟随。
async function saveOrder(ids: Array<WorkspaceView["workspace_id"]>): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    await api.workspace.reorder({ workspace_ids: ids });
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

function sortWorkspace(index: number, direction: "up" | "down" | "top"): void {
  const ids: Array<WorkspaceView["workspace_id"]> = workspaces.value.map(
    (item) => item.workspace_id,
  );
  const moved = ids[index];
  if (moved === undefined) {
    return;
  }
  ids.splice(index, 1);
  if (direction === "top") {
    ids.unshift(moved);
  } else if (direction === "up") {
    ids.splice(Math.max(0, index - 1), 0, moved);
  } else {
    ids.splice(Math.min(ids.length, index + 1), 0, moved);
  }
  void saveOrder(ids);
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

watch(
  () => store.workspaceChoosePulse.value,
  (pending) => {
    if (!pending) {
      return;
    }
    playChoosePulse();
    store.clearWorkspaceChoosePulse();
  },
  { immediate: true },
);

onMounted(() => {
  if (pathValue.value.trim().length > 0) {
    void checkPath();
  }
});

onBeforeUnmount(() => {
  if (choosePulseTimer !== null) {
    clearTimeout(choosePulseTimer);
    choosePulseTimer = null;
  }
  if (choosePulseFrame !== null) {
    cancelAnimationFrame(choosePulseFrame);
    choosePulseFrame = null;
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-global-workspace"
    :title="t('globalWorkspaces.title')"
    :description="t('globalWorkspaces.desc')"
  >
    <template #actions>
      <Button
        variant="outline"
        size="sm"
        bem="cogx-page-global-workspace__onboarding-button"
        @click="store.openGuide()"
      >
        {{ t("onboarding.reopen") }}
      </Button>
    </template>
    <SectionCard
      block="cogx-page-global-workspace__register-card"
      :title="t('globalWorkspaces.registerTitle')"
    >
      <WorkspaceRegisterForm
        ref="registerForm"
        :path-value="pathValue"
        :picking="picking"
        :checking="checking"
        :valid="pathValid"
        :invalid-reason="invalidReason"
        :busy="registering"
        :pulse-choose="choosePulse"
        @update-path="pathValue = $event"
        @choose-dir="chooseDirectory"
        @register="register"
      />
    </SectionCard>
    <div class="cogx-page-global-workspace__list-section flex flex-col gap-3">
      <div class="cogx-page-global-workspace__list-header flex items-baseline gap-2">
        <h2 class="cogx-page-global-workspace__list-title text-sm font-medium text-foreground">
          {{ t("globalWorkspaces.listTitle") }}
        </h2>
        <span class="cogx-page-global-workspace__list-count text-xs text-muted-foreground">
          {{ workspaces.length }}
        </span>
      </div>
      <div v-if="workspaces.length === 0" class="cogx-page-global-workspace__empty">
        <EmptyState :title="t('globalWorkspaces.empty')" />
      </div>
      <div v-else class="cogx-page-global-workspace__list flex flex-col gap-3">
        <WorkspaceListItem
          v-for="(workspace, index) in workspaces"
          :key="workspace.workspace_id"
          :workspace="workspace"
          :is-first="index === 0"
          :is-last="index === workspaces.length - 1"
          @enter="enterWorkspace(workspace.workspace_id)"
          @toggle-open="toggleOpen(workspace)"
          @open-dir="openWorkspaceDir(workspace)"
          @rename="renameWorkspace(workspace)"
          @move="moveWorkspace(workspace)"
          @relocate="relocateWorkspace(workspace)"
          @unregister="askUnregister(workspace)"
          @sort-up="sortWorkspace(index, 'up')"
          @sort-down="sortWorkspace(index, 'down')"
          @sort-top="sortWorkspace(index, 'top')"
        />
      </div>
      <p class="cogx-page-global-workspace__reorder-hint text-xs text-muted-foreground">
        {{ t("globalWorkspaces.reorderHint") }}
      </p>
    </div>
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
          <Button
            bem="cogx-page-global-workspace__rename-cancel-button"
            variant="outline"
            @click="renameTarget = null"
          >
            {{ t("common.cancel") }}
          </Button>
          <Button bem="cogx-page-global-workspace__rename-save-button" @click="confirmRename">
            {{ t("common.save") }}
          </Button>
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
