<script setup lang="ts">
// 工作区 → 工作区偏好：展示名称/短 ID/主题色、打开关闭、目录入口与随启动开关。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExternalEditor } from "@cogx/shared/types/ExternalEditor";
import { useControlStore } from "@src/control/context";
import type { WorkspaceUpdateParams } from "@cogx/shared/types/WorkspaceUpdateParams";
import { errorMessage } from "@cogx/ui-api";

type WorkspaceUpdatePatch = Omit<WorkspaceUpdateParams, "workspace_id">;

const { t } = useI18n();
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
      if (!window.confirm(t("workspacePrefs.confirmClose"))) {
        return;
      }
      await api.workspace.close({ workspace_id: workspace.workspace_id });
    } else {
      await api.workspace.open({ workspace_id: workspace.workspace_id });
    }
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t(
      workspace.open ? "workspacePrefs.closedNotice" : "workspacePrefs.openedNotice",
    );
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
    await api.workspace.set({ workspace_id: workspace.workspace_id, open_on_startup: next });
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t(next ? "workspacePrefs.startupOn" : "workspacePrefs.startupOff");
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
    notice.value = t("workspacePrefs.copied");
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function openDirectory(): Promise<void> {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  try {
    await api.workspace.open_dir({ workspace_id: workspace.workspace_id });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function openEditor(): Promise<void> {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  try {
    await api.workspace.open_editor({ workspace_id: workspace.workspace_id });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function updatePreferences(patch: WorkspaceUpdatePatch): Promise<void> {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  try {
    await api.workspace.set({ workspace_id: workspace.workspace_id, ...patch });
    await store.refreshWorkspaces(workspace.workspace_id);
    notice.value = t("workspacePrefs.prefsSaved");
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function setClearAuth(next: boolean): void {
  void updatePreferences({ clear_auth_on_update: next });
}

function setEditor(next: string): void {
  void updatePreferences({ external_editor: next as ExternalEditor });
}
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("workspacePrefs.title") }}</h2>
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
          {{ selectedWorkspace.open ? t("workspacePrefs.running") : t("workspacePrefs.notOpen") }}
        </span>
        <span
          v-if="selectedWorkspace.missing"
          class="rounded bg-rose-100 px-1.5 py-0.5 text-[10px] text-rose-700"
        >
          {{ t("workspacePrefs.missingTag") }}
        </span>
      </div>
      <p class="break-all text-[11px] text-slate-500">{{ selectedWorkspace.path }}</p>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="toggleOpen"
        >
          {{
            selectedWorkspace.open
              ? t("workspacePrefs.closeAction")
              : t("workspacePrefs.openAction")
          }}
        </button>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:opacity-50"
          :disabled="selectedWorkspace.missing"
          @click="openDirectory"
        >
          {{ t("workspacePrefs.openDirAction") }}
        </button>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:opacity-50"
          :disabled="selectedWorkspace.missing"
          @click="openEditor"
        >
          {{ t("workspacePrefs.openEditorAction") }}
        </button>
        <label class="flex items-center gap-1.5 text-xs text-slate-600">
          <span>{{ t("workspacePrefs.externalEditorLabel") }}</span>
          <select
            class="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px]"
            :value="selectedWorkspace.preferences.external_editor"
            @change="setEditor(($event.target as HTMLSelectElement).value)"
          >
            <option value="vscode">{{ t("workspacePrefs.editorVscode") }}</option>
            <option value="cursor">{{ t("workspacePrefs.editorCursor") }}</option>
          </select>
        </label>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="copyId"
        >
          {{ t("workspacePrefs.copyId") }}
        </button>
        <label class="flex items-center gap-1.5 text-xs text-slate-600">
          <input
            type="checkbox"
            :checked="selectedWorkspace.open_on_startup"
            @change="toggleStartup(($event.target as HTMLInputElement).checked)"
          />
          {{ t("workspacePrefs.startupLabel") }}
        </label>
      </div>
      <div class="flex flex-col gap-1 rounded border border-slate-200 bg-slate-50/70 p-3">
        <label class="flex items-center gap-1.5 text-xs text-slate-700">
          <input
            type="checkbox"
            :checked="selectedWorkspace.preferences.clear_auth_on_update"
            @change="setClearAuth(($event.target as HTMLInputElement).checked)"
          />
          {{ t("workspacePrefs.clearAuthLabel") }}
        </label>
        <p class="text-[11px] text-slate-500">{{ t("workspacePrefs.clearAuthHint") }}</p>
      </div>
      <p class="text-[11px] text-slate-500">{{ t("workspacePrefs.hint") }}</p>
    </template>
    <p v-else class="text-xs text-slate-400">{{ t("workspacePrefs.pickWorkspace") }}</p>
  </section>
</template>
