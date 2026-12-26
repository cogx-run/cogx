<script setup lang="ts">
// 工作区 → 场景预设：预设列表、新建/编辑、删除与打开。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { Button } from "@src/components/ui/button";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import PresetForm from "@src/control/pages/workspace/PresetForm.vue";
import PresetListItem from "@src/control/pages/workspace/PresetListItem.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace } = store;

const presets = ref<PresetView[]>([]);
const plugins = ref<PluginViewModel[]>([]);
const loading = ref(false);
const savingPreset = ref(false);
const formOpen = ref(false);
const editingPreset = ref<PresetView | null>(null);
const pendingDelete = ref<PresetView | null>(null);

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    presets.value = [];
    plugins.value = [];
    return;
  }
  loading.value = true;
  try {
    const [nextPlugins, nextPresets] = await Promise.all([
      loadPluginModels(api, workspaceId),
      api.preset.list({ workspace_id: workspaceId }),
    ]);
    plugins.value = nextPlugins;
    presets.value = nextPresets.presets;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

const { notice, run } = usePageNotice(refresh);

function openCreate(): void {
  editingPreset.value = null;
  formOpen.value = true;
}

function openEdit(preset: PresetView): void {
  editingPreset.value = preset;
  formOpen.value = true;
}

function cancelForm(): void {
  formOpen.value = false;
}

// 保存表单：成功后关闭表单并刷新列表。
async function savePreset(input: PresetInput): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || savingPreset.value) {
    return;
  }
  savingPreset.value = true;
  try {
    await run(async () => {
      await api.preset.set({ workspace_id: workspaceId, preset: input });
      formOpen.value = false;
    }, t("workspacePresets.savedNotice"));
  } finally {
    savingPreset.value = false;
  }
}

function askDelete(preset: PresetView): void {
  pendingDelete.value = preset;
}

function confirmDelete(): void {
  const preset = pendingDelete.value;
  const workspaceId = selectedWorkspaceId.value;
  pendingDelete.value = null;
  if (preset === null || workspaceId === null) {
    return;
  }
  void run(
    () => api.preset.delete({ workspace_id: workspaceId, preset_id: preset.preset_id }),
    t("workspacePresets.deletedNotice", { name: preset.name }),
  );
}

function openPreset(preset: PresetView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    async () => {
      const result = await api.preset.open({
        workspace_id: workspaceId,
        preset_id: preset.preset_id,
      });
      if (result.preset.running_place === "embedded") {
        await api.workspace.open({ workspace_id: workspaceId });
      }
    },
    t("workspacePresets.openedNotice", { name: preset.name }),
  );
}

useActivePage({
  domain: "workspace",
  menu: "presets",
  refresh,
  pushEvents: ["plugins-changed", "presets-changed"],
});
</script>

<template>
  <PageShell
    :title="t('workspacePresets.title')"
    :description="
      t('workspacePresets.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <template #actions>
      <Button variant="outline" :loading="loading" @click="refresh">
        {{ t("workspacePresets.refresh") }}
      </Button>
      <Button @click="openCreate">{{ t("workspacePresets.newPreset") }}</Button>
    </template>
    <PresetForm
      v-if="formOpen"
      :key="editingPreset?.preset_id ?? 'new'"
      :preset="editingPreset"
      :plugins="plugins"
      :busy="savingPreset"
      @save="savePreset"
      @cancel="cancelForm"
    />
    <p v-if="loading" class="text-sm text-muted-foreground">{{ t("workspacePresets.loading") }}</p>
    <EmptyState v-else-if="presets.length === 0" :title="t('workspacePresets.empty')" />
    <div v-else class="flex flex-col gap-2">
      <PresetListItem
        v-for="preset in presets"
        :key="preset.preset_id"
        :preset="preset"
        :plugins="plugins"
        @edit="openEdit(preset)"
        @open="openPreset(preset)"
        @delete="askDelete(preset)"
      />
    </div>
    <ConfirmDialog
      :open="pendingDelete !== null"
      :title="t('workspacePresets.delete')"
      :description="
        pendingDelete !== null
          ? t('workspacePresets.confirmDelete', { name: pendingDelete.name })
          : ''
      "
      :confirm-text="t('workspacePresets.delete')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingDelete = null;
          }
        }
      "
      @confirm="confirmDelete"
    />
  </PageShell>
</template>
