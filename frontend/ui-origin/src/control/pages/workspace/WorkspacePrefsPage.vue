<script setup lang="ts">
// 工作区 → 工作区偏好：展示名称/短 ID、打开关闭、目录入口、外部编辑器与偏好开关。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExternalEditor } from "@cogx/shared/types/ExternalEditor";
import type { WorkspaceUpdateParams } from "@cogx/shared/types/WorkspaceUpdateParams";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";

type WorkspaceUpdatePatch = Omit<WorkspaceUpdateParams, "workspace_id">;

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspace, selectedWorkspaceId } = store;
const notice = useToastNotice();
const pendingClose = ref(false);
const pendingAction = ref<string | null>(null);

// 统一执行偏好操作：同一时间只允许一个请求，避免重复点击产生竞态。
async function runAction(key: string, operation: () => Promise<void>): Promise<void> {
  if (pendingAction.value !== null) {
    return;
  }
  pendingAction.value = key;
  try {
    await operation();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    pendingAction.value = null;
  }
}

function closeWorkspace(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("toggle", async () => {
    await api.workspace.close({ workspace_id: workspace.workspace_id });
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t("workspacePrefs.closedNotice");
  });
}

function toggleOpen(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null || pendingAction.value !== null) {
    return;
  }
  if (workspace.open) {
    pendingClose.value = true;
    return;
  }
  void runAction("toggle", async () => {
    await api.workspace.open({ workspace_id: workspace.workspace_id });
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t("workspacePrefs.openedNotice");
  });
}

function toggleStartup(next: boolean): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("startup", async () => {
    await api.workspace.set({ workspace_id: workspace.workspace_id, open_on_startup: next });
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t(next ? "workspacePrefs.startupOn" : "workspacePrefs.startupOff");
  });
}

async function copyId(): Promise<void> {
  if (selectedWorkspaceId.value === null) {
    return;
  }
  try {
    await navigator.clipboard.writeText(selectedWorkspaceId.value);
    notice.value = t("workspacePrefs.copied");
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function openDirectory(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("dir", async () => {
    await api.workspace.open_dir({ workspace_id: workspace.workspace_id });
  });
}

function openEditor(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("editor", async () => {
    await api.workspace.open_editor({ workspace_id: workspace.workspace_id });
  });
}

function updatePreferences(patch: WorkspaceUpdatePatch): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("prefs", async () => {
    await api.workspace.set({ workspace_id: workspace.workspace_id, ...patch });
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t("workspacePrefs.prefsSaved");
  });
}

function setClearAuth(next: boolean): void {
  updatePreferences({ clear_auth_on_update: next });
}

function setEditor(next: string): void {
  updatePreferences({ external_editor: next as ExternalEditor });
}

function confirmClose(): void {
  pendingClose.value = false;
  closeWorkspace();
}
</script>

<template>
  <PageShell :title="t('workspacePrefs.title')">
    <template v-if="selectedWorkspace !== null">
      <SectionCard>
        <div class="flex flex-wrap items-center gap-2">
          <span class="text-base font-medium text-foreground">{{ selectedWorkspace.name }}</span>
          <Badge variant="secondary">{{ selectedWorkspace.workspace_id }}</Badge>
          <Badge :variant="selectedWorkspace.open ? 'default' : 'secondary'">
            {{ selectedWorkspace.open ? t("workspacePrefs.running") : t("workspacePrefs.notOpen") }}
          </Badge>
          <Badge v-if="selectedWorkspace.missing" variant="destructive">
            {{ t("workspacePrefs.missingTag") }}
          </Badge>
        </div>
        <p class="cogx-selectable break-all text-sm text-muted-foreground">
          {{ selectedWorkspace.path }}
        </p>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            :loading="pendingAction === 'toggle'"
            :disabled="pendingAction !== null && pendingAction !== 'toggle'"
            @click="toggleOpen"
          >
            {{
              selectedWorkspace.open
                ? t("workspacePrefs.closeAction")
                : t("workspacePrefs.openAction")
            }}
          </Button>
          <Button
            variant="outline"
            :loading="pendingAction === 'dir'"
            :disabled="
              selectedWorkspace.missing || (pendingAction !== null && pendingAction !== 'dir')
            "
            @click="openDirectory"
          >
            {{ t("workspacePrefs.openDirAction") }}
          </Button>
          <Button
            variant="outline"
            :loading="pendingAction === 'editor'"
            :disabled="
              selectedWorkspace.missing || (pendingAction !== null && pendingAction !== 'editor')
            "
            @click="openEditor"
          >
            {{ t("workspacePrefs.openEditorAction") }}
          </Button>
          <Select
            :model-value="selectedWorkspace.preferences.external_editor"
            :disabled="pendingAction !== null"
            @update:model-value="(value) => setEditor(String(value))"
          >
            <SelectTrigger class="h-9 w-40" :aria-label="t('workspacePrefs.externalEditorLabel')">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="vscode">{{ t("workspacePrefs.editorVscode") }}</SelectItem>
              <SelectItem value="cursor">{{ t("workspacePrefs.editorCursor") }}</SelectItem>
            </SelectContent>
          </Select>
          <Button variant="outline" :disabled="pendingAction !== null" @click="copyId">
            {{ t("workspacePrefs.copyId") }}
          </Button>
        </div>
      </SectionCard>
      <SettingRow :title="t('workspacePrefs.startupLabel')">
        <Checkbox
          id="cogx-workspace-startup"
          :model-value="selectedWorkspace.open_on_startup"
          :disabled="pendingAction !== null"
          @update:model-value="toggleStartup($event === true)"
        />
      </SettingRow>
      <SettingRow
        :title="t('workspacePrefs.clearAuthLabel')"
        :description="t('workspacePrefs.clearAuthHint')"
      >
        <Checkbox
          id="cogx-workspace-clear-auth"
          :model-value="selectedWorkspace.preferences.clear_auth_on_update"
          :disabled="pendingAction !== null"
          @update:model-value="setClearAuth($event === true)"
        />
      </SettingRow>
      <p class="text-xs text-muted-foreground">{{ t("workspacePrefs.hint") }}</p>
    </template>
    <SectionCard v-else>
      <EmptyState :title="t('workspacePrefs.pickWorkspace')" />
    </SectionCard>
    <ConfirmDialog
      :open="pendingClose"
      :title="t('workspacePrefs.closeAction')"
      :description="t('workspacePrefs.confirmClose')"
      :confirm-text="t('workspacePrefs.closeAction')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          pendingClose = open;
        }
      "
      @confirm="confirmClose"
    />
  </PageShell>
</template>
