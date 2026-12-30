<script setup lang="ts">
// 工作区 → 工作区设置：展示名称/短 ID、启动与关闭主窗、定位主窗、行为偏好与随主窗启动目标。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { StartupTarget } from "@cogx/shared/types/StartupTarget";
import type { WorkspaceUpdateParams } from "@cogx/shared/types/WorkspaceUpdateParams";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";
import { Label } from "@src/components/ui/label";
import LauncherIcon from "@src/components/LauncherIcon.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";
import WorkspaceAutoStartPicker from "@src/control/pages/workspace/WorkspaceAutoStartPicker.vue";

type WorkspaceUpdatePatch = Omit<WorkspaceUpdateParams, "workspace_id">;

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspace, selectedWorkspaceId } = store;
const notice = useToastNotice();
const pendingAction = ref<string | null>(null);
const launchers = ref<LauncherView[]>([]);

const directoryLaunchers = computed(() => launchers.value.filter((item) => item.open_directory));
const selectedOpenWith = computed<string[]>(
  () => selectedWorkspace.value?.preferences.open_with ?? [],
);
const openWithSummary = computed(() => {
  const values = selectedOpenWith.value;
  if (values.length === 0) {
    return t("workspacePrefs.openWithNone");
  }
  const names: string[] = [];
  for (const value of values) {
    const found = launchers.value.find((item) => item.launcher_id === value);
    names.push(found !== undefined ? found.name : value);
  }
  return names.join("、");
});
const autoStartTargets = computed<StartupTarget[]>(
  () => selectedWorkspace.value?.preferences.auto_start ?? [],
);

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
  });
}

function toggleOpen(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null || pendingAction.value !== null) {
    return;
  }
  if (workspace.open) {
    closeWorkspace();
    return;
  }
  void runAction("toggle", async () => {
    await api.workspace.open({ workspace_id: workspace.workspace_id });
    await store.refreshWorkspaces(workspace.workspace_id);
  });
}

// 定位工作区：请求 Rust 启动或聚焦该工作区主窗。
function locateWorkspace(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("locate", async () => {
    await api.workspace.open({ workspace_id: workspace.workspace_id });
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

function updatePreferences(patch: WorkspaceUpdatePatch): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("prefs", async () => {
    await api.workspace.update({ workspace_id: workspace.workspace_id, ...patch });
    await store.refreshWorkspaces(workspace.workspace_id);
  });
}

function setClearAuth(next: boolean): void {
  updatePreferences({ clear_auth_on_update: next });
}

function setKeepTabs(next: boolean): void {
  updatePreferences({ keep_tabs_on_close: next });
}

function setAutoStart(next: StartupTarget[]): void {
  updatePreferences({ auto_start: next });
}

// 加载启动器列表，供“打开工作区时使用”下拉框展示全部可打开目录的启动器。
async function loadLaunchers(): Promise<void> {
  try {
    const result = await api.launcher.list();
    launchers.value = result.launchers;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

useActivePage({
  domain: "workspace",
  menu: "prefs",
  refresh: loadLaunchers,
});

// 勾选或取消一种打开方式；至少保留一项，避免“打开工作区”无动作。
function toggleOpenWith(value: string): void {
  const current = selectedOpenWith.value;
  if (current.includes(value)) {
    if (current.length <= 1) {
      notice.value = t("workspacePrefs.openWithAtLeastOne");
      return;
    }
    updatePreferences({ open_with: current.filter((item) => item !== value) });
    return;
  }
  updatePreferences({ open_with: [...current, value] });
}

// 联动关闭所有插件：关闭工作区主窗并终止工作区内全部插件运行。
function closeWithPlugins(): void {
  const workspace = selectedWorkspace.value;
  if (workspace === null) {
    return;
  }
  void runAction("close-all", async () => {
    await api.workspace.close({ workspace_id: workspace.workspace_id, stop_plugins: true });
    await store.refreshWorkspaces(workspace.workspace_id);
  });
}
</script>

<template>
  <PageShell
    block="cogx-page-workspace-prefs"
    :title="t('workspacePrefs.title')"
    :description="t('workspacePrefs.desc')"
  >
    <template v-if="selectedWorkspace !== null">
      <SectionCard block="cogx-page-workspace-prefs__overview-card">
        <div class="cogx-page-workspace-prefs__identity-row flex flex-wrap items-center gap-2">
          <span
            class="cogx-page-workspace-prefs__identity-name text-base font-medium text-foreground"
          >
            {{ selectedWorkspace.name }}
          </span>
          <Badge variant="secondary">{{ selectedWorkspace.workspace_id }}</Badge>
          <Badge :variant="selectedWorkspace.open ? 'default' : 'secondary'">
            {{ selectedWorkspace.open ? t("workspacePrefs.running") : t("workspacePrefs.notOpen") }}
          </Badge>
          <Badge v-if="selectedWorkspace.missing" variant="destructive">
            {{ t("workspacePrefs.missingTag") }}
          </Badge>
        </div>
        <p
          class="cogx-page-workspace-prefs__path cogx-selectable break-all text-sm text-muted-foreground"
        >
          {{ selectedWorkspace.path }}
        </p>
        <div class="cogx-page-workspace-prefs__actions flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            bem="cogx-page-workspace-prefs__toggle-button"
            :loading="pendingAction === 'toggle'"
            :disabled="selectedWorkspace.missing"
            @click="toggleOpen"
          >
            {{
              selectedWorkspace.open
                ? t("workspacePrefs.closeAction")
                : t("workspacePrefs.launchAction")
            }}
          </Button>
          <Button
            v-if="selectedWorkspace.open"
            variant="outline"
            bem="cogx-page-workspace-prefs__close-all-button"
            :loading="pendingAction === 'close-all'"
            :disabled="selectedWorkspace.missing"
            @click="closeWithPlugins"
          >
            {{ t("workspacePrefs.closeWithPluginsAction") }}
          </Button>
          <Button
            v-if="selectedWorkspace.open"
            variant="outline"
            bem="cogx-page-workspace-prefs__locate-button"
            :loading="pendingAction === 'locate'"
            :disabled="selectedWorkspace.missing"
            @click="locateWorkspace"
          >
            {{ t("workspacePrefs.locateAction") }}
          </Button>
          <Button
            variant="outline"
            bem="cogx-page-workspace-prefs__open-dir-button"
            :loading="pendingAction === 'dir'"
            :disabled="selectedWorkspace.missing"
            @click="openDirectory"
          >
            {{ t("workspacePrefs.openWorkspaceAction") }}
          </Button>
          <Button variant="outline" bem="cogx-page-workspace-prefs__copy-id-button" @click="copyId">
            {{ t("workspacePrefs.copyId") }}
          </Button>
        </div>
      </SectionCard>

      <SectionCard
        block="cogx-page-workspace-prefs__behavior-card"
        :title="t('workspacePrefs.behaviorTitle')"
      >
        <SettingRow
          :title="t('workspacePrefs.keepTabsLabel')"
          :description="t('workspacePrefs.keepTabsHint')"
        >
          <Checkbox
            id="cogx-workspace-keep-tabs"
            :model-value="selectedWorkspace.preferences.keep_tabs_on_close"
            :disabled="pendingAction === 'prefs'"
            @update:model-value="setKeepTabs($event === true)"
          />
        </SettingRow>
        <SettingRow
          :title="t('workspacePrefs.openWithLabel')"
          :description="t('workspacePrefs.openWithHint')"
        >
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <button
                type="button"
                class="cogx-page-workspace-prefs__open-with-button cogx-hover cogx-hover--subtle flex min-h-6 w-64 cursor-pointer flex-wrap items-center text-left text-xs text-foreground disabled:cursor-not-allowed disabled:opacity-50"
                :disabled="selectedWorkspace.missing || pendingAction === 'prefs'"
              >
                <span
                  class="cogx-page-workspace-prefs__open-with-text whitespace-normal break-words"
                  >{{ openWithSummary }}</span
                >
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="min-w-44">
              <DropdownMenuItem
                v-for="option in directoryLaunchers"
                :key="option.launcher_id"
                @select.prevent="toggleOpenWith(option.launcher_id)"
              >
                <span class="w-4 text-center text-xs">
                  {{ selectedOpenWith.includes(option.launcher_id) ? "✓" : "" }}
                </span>
                <LauncherIcon
                  :icon="option.icon"
                  :name="option.name"
                  class="cogx-page-workspace-prefs__open-with-icon"
                  size-class="size-4"
                />
                <span class="truncate">{{ option.name }}</span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </SettingRow>
        <SettingRow
          :title="t('workspacePrefs.clearAuthLabel')"
          :description="t('workspacePrefs.clearAuthHint')"
        >
          <Checkbox
            id="cogx-workspace-clear-auth"
            :model-value="selectedWorkspace.preferences.clear_auth_on_update"
            :disabled="pendingAction === 'prefs'"
            @update:model-value="setClearAuth($event === true)"
          />
        </SettingRow>
        <SettingRow
          :title="t('workspacePrefs.autoStartLabel')"
          :description="t('workspacePrefs.autoStartHint')"
        >
          <WorkspaceAutoStartPicker
            :workspace-id="selectedWorkspace.workspace_id"
            :model-value="autoStartTargets"
            :disabled="pendingAction === 'prefs'"
            @update:model-value="setAutoStart"
          />
        </SettingRow>
      </SectionCard>
      <p class="cogx-page-workspace-prefs__hint text-xs text-muted-foreground">
        {{ t("workspacePrefs.hint") }}
      </p>
    </template>
    <SectionCard v-else block="cogx-page-workspace-prefs__empty-card">
      <EmptyState :title="t('workspacePrefs.pickWorkspace')" />
    </SectionCard>
  </PageShell>
</template>
