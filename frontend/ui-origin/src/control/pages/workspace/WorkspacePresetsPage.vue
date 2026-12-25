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
import PresetForm from "@src/control/pages/workspace/PresetForm.vue";
import PresetListItem from "@src/control/pages/workspace/PresetListItem.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace } = store;

const presets = ref<PresetView[]>([]);
const plugins = ref<PluginViewModel[]>([]);
const loading = ref(false);
const formOpen = ref(false);
const editingPreset = ref<PresetView | null>(null);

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
function savePreset(input: PresetInput): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    await api.preset.set({ workspace_id: workspaceId, preset: input });
    formOpen.value = false;
  }, t("workspacePresets.savedNotice"));
}

function removePreset(preset: PresetView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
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
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspacePresets.title") }}</h2>
        <p class="text-xs text-slate-500">
          {{
            t("workspacePresets.desc", {
              name: selectedWorkspace?.name ?? t("common.notSelectedWorkspace"),
            })
          }}
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="refresh"
        >
          {{ t("workspacePresets.refresh") }}
        </button>
        <button
          type="button"
          class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
          @click="openCreate"
        >
          {{ t("workspacePresets.newPreset") }}
        </button>
      </div>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>

    <PresetForm
      v-if="formOpen"
      :key="editingPreset?.preset_id ?? 'new'"
      :preset="editingPreset"
      :plugins="plugins"
      @save="savePreset"
      @cancel="cancelForm"
    />

    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspacePresets.loading") }}</p>
    <p v-else-if="presets.length === 0" class="text-xs text-slate-400">
      {{ t("workspacePresets.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <PresetListItem
        v-for="preset in presets"
        :key="preset.preset_id"
        :preset="preset"
        :plugins="plugins"
        @edit="openEdit(preset)"
        @open="openPreset(preset)"
        @delete="removePreset(preset)"
      />
    </div>
  </section>
</template>
