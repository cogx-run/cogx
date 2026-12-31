<script setup lang="ts">
// 工作区 → 分屏预设：预设列表、新建/编辑、删除与打开。

import { nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { Button } from "@src/components/ui/button";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import PresetListItem from "@src/control/pages/workspace/PresetListItem.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, plugins, presets, settingsFocus } = store;

const loading = ref(false);
const pendingDelete = ref<PresetView | null>(null);
const highlightedPresetId = ref<string | null>(null);

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    await Promise.all([store.refreshPlugins(), store.refreshPresets()]);
  } finally {
    loading.value = false;
  }
}

const { notice, run } = usePageNotice();

// 在独立详情窗口新建或编辑分屏预设：新建时目标为空。
function openPresetDetail(presetId: string, title: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void api.view
    .open_detail({ workspace_id: workspaceId, kind: "preset", target_id: presetId, title })
    .catch((error: unknown) => {
      notice.value = errorMessage(error);
    });
}

function openCreate(): void {
  openPresetDetail("", t("presetDetail.newTitle"));
}

function openEdit(preset: PresetView): void {
  openPresetDetail(preset.preset_id, preset.name);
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
  void run(() => api.preset.delete({ workspace_id: workspaceId, preset_id: preset.preset_id }));
}

function openPreset(preset: PresetView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    const result = await api.preset.run({
      workspace_id: workspaceId,
      preset_id: preset.preset_id,
    });
    if (result.preset.running_place === "embedded") {
      await api.workspace.open({ workspace_id: workspaceId });
    }
  });
}

// 处理 settings-open 定位：高亮并滚动到目标分屏预设。
watch(
  settingsFocus,
  (focus) => {
    if (
      focus === null ||
      focus.preset_id.length === 0 ||
      focus.workspace_id !== selectedWorkspaceId.value
    ) {
      return;
    }
    highlightedPresetId.value = focus.preset_id;
    void refresh().then(async () => {
      await nextTick();
      const node = document.querySelector(`[data-preset-id="${CSS.escape(focus.preset_id)}"]`);
      if (node instanceof HTMLElement) {
        node.scrollIntoView({ behavior: "smooth", block: "center" });
      }
    });
  },
  { immediate: true },
);
</script>

<template>
  <PageShell
    block="cogx-page-workspace-presets"
    :title="t('workspacePresets.title')"
    :description="
      t('workspacePresets.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <template #actions>
      <Button
        variant="outline"
        bem="cogx-page-workspace-presets__refresh-button"
        :loading="loading"
        @click="refresh"
      >
        {{ t("workspacePresets.refresh") }}
      </Button>
      <Button bem="cogx-page-workspace-presets__create-button" @click="openCreate">
        {{ t("workspacePresets.newPreset") }}
      </Button>
    </template>
    <EmptyState v-if="!loading && presets.length === 0" :title="t('workspacePresets.empty')" />
    <div
      v-else-if="presets.length > 0"
      class="cogx-page-workspace-presets__list flex flex-col gap-2"
    >
      <PresetListItem
        v-for="preset in presets"
        :key="preset.preset_id"
        :preset="preset"
        :plugins="plugins"
        :highlighted="highlightedPresetId === preset.preset_id"
        @edit="openEdit(preset)"
        @open="openPreset(preset)"
        @delete="askDelete(preset)"
        @dismiss-highlight="highlightedPresetId = null"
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
