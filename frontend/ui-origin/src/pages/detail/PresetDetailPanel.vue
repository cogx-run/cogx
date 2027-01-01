<script setup lang="ts">
// 独立分屏预设详情/编辑面板：新建与编辑共用同一窗口，保存后刷新或关闭窗口。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { Spinner } from "@src/components/ui/spinner";
import PresetForm from "@src/control/pages/workspace/PresetForm.vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  presetId: string;
}>();

const emit = defineEmits<{ title: [title: string] }>();

const { t } = useI18n();
const api = props.client.api;

const preset = ref<PresetView | null>(null);
const plugins = ref<PluginViewModel[]>([]);
const loading = ref(true);
const saving = ref(false);
const error = ref<string | null>(null);
const saved = ref(false);

// 拉取插件候选与预设详情；新建时 presetId 为空。
async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    const [models, presetResult] = await Promise.all([
      loadPluginModels(api, props.workspaceId, { includeRuntime: false }),
      api.preset.list({ workspace_id: props.workspaceId, page_size: 200 }),
    ]);
    plugins.value = models;
    if (props.presetId.length === 0) {
      preset.value = null;
      emit("title", t("presetDetail.newTitle"));
      return;
    }
    const found = presetResult.items.find((item) => item.preset_id === props.presetId) ?? null;
    if (found === null) {
      error.value = t("presetDetail.notFound");
      return;
    }
    preset.value = found;
    emit("title", found.name);
  } catch (cause) {
    error.value = errorMessage(cause);
  } finally {
    loading.value = false;
  }
}

async function savePreset(input: PresetInput): Promise<void> {
  if (saving.value) {
    return;
  }
  saving.value = true;
  error.value = null;
  saved.value = false;
  try {
    const result = await api.preset.save({ workspace_id: props.workspaceId, preset: input });
    if (props.presetId.length === 0) {
      await api.window.close();
      return;
    }
    preset.value = result;
    emit("title", result.name);
    saved.value = true;
  } catch (cause) {
    error.value = errorMessage(cause);
  } finally {
    saving.value = false;
  }
}

function cancel(): void {
  void api.window.close();
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="cogx-preset-detail flex min-h-full flex-1 flex-col gap-3">
    <div
      v-if="loading"
      class="cogx-preset-detail__loading flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground"
    >
      <Spinner class="size-4" />
      <span>{{ t("presetDetail.loading") }}</span>
    </div>
    <div
      v-else-if="error !== null && preset === null && props.presetId.length > 0"
      class="cogx-preset-detail__error cogx-selectable p-6 text-sm text-destructive"
    >
      {{ error }}
    </div>
    <template v-else>
      <div
        v-if="error !== null"
        class="cogx-preset-detail__notice mx-4 mt-4 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive"
      >
        {{ error }}
      </div>
      <p
        v-else-if="saved"
        class="cogx-preset-detail__saved px-4 pt-4 text-xs text-muted-foreground"
      >
        {{ t("presetDetail.saved") }}
      </p>
      <PresetForm
        :key="preset?.preset_id ?? 'new'"
        :preset="preset"
        :plugins="plugins"
        :busy="saving"
        @save="savePreset"
        @cancel="cancel"
      />
    </template>
  </div>
</template>
