<script setup lang="ts">
// 启动偏好单行：工作区下拉框、可选插件/分屏预设下拉框与启用勾选框。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { StartupEntry } from "@cogx/shared/types/StartupEntry";
import type { StartupTarget } from "@cogx/shared/types/StartupTarget";
import type { StartupTargetKind } from "@cogx/shared/types/StartupTargetKind";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Spinner } from "@src/components/ui/spinner";
import { PhX } from "@phosphor-icons/vue";

const NO_TARGET_VALUE = "__none__";

const props = defineProps<{
  entry: StartupEntry;
  workspaces: WorkspaceView[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  update: [entry: StartupEntry];
  remove: [];
}>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const loading = ref(false);
const loadError = ref<string | null>(null);
let loadToken = 0;

const selectedTargetValue = computed<string>(() => {
  const target = props.entry.target;
  if (target === null) {
    return NO_TARGET_VALUE;
  }
  return `${target.kind}:${target.target_id}`;
});

const targetPlaceholder = computed(() =>
  loading.value ? t("globalStartup.loadingTargets") : t("globalStartup.entryTarget"),
);

// 加载指定工作区可启动的插件与分屏预设；过滤规则与壁纸模式一致。
async function loadTargets(workspaceId: string): Promise<void> {
  loadToken += 1;
  const current = loadToken;
  loading.value = true;
  loadError.value = null;
  plugins.value = [];
  presets.value = [];
  if (workspaceId.length === 0) {
    loading.value = false;
    return;
  }
  try {
    const [models, presetResult] = await Promise.all([
      loadPluginModels(api, workspaceId, { includeRuntime: false }),
      api.preset.list({ workspace_id: workspaceId, page_size: 200 }),
    ]);
    if (current !== loadToken) {
      return;
    }
    plugins.value = models.filter(
      (plugin) => plugin.installed && !plugin.is_weblet && plugin.enabled && plugin.added,
    );
    presets.value = presetResult.presets;
  } catch (error) {
    if (current === loadToken) {
      loadError.value = errorMessage(error);
    }
  } finally {
    if (current === loadToken) {
      loading.value = false;
    }
  }
}

function onWorkspaceChange(value: unknown): void {
  const workspaceId = String(value ?? "");
  emit("update", { ...props.entry, workspace_id: workspaceId, target: null });
}

function onTargetChange(value: unknown): void {
  const next = String(value ?? "");
  if (next === NO_TARGET_VALUE) {
    emit("update", { ...props.entry, target: null });
    return;
  }
  const separator = next.indexOf(":");
  if (separator <= 0) {
    return;
  }
  const kind = next.slice(0, separator);
  const targetId = next.slice(separator + 1);
  if ((kind !== "plugin" && kind !== "preset") || targetId.length === 0) {
    return;
  }
  const target: StartupTarget = { kind: kind as StartupTargetKind, target_id: targetId };
  emit("update", { ...props.entry, target });
}

function toggleEnabled(next: boolean): void {
  emit("update", { ...props.entry, enabled: next });
}

watch(
  () => props.entry.workspace_id,
  (workspaceId) => {
    void loadTargets(workspaceId);
  },
  { immediate: true },
);
</script>

<template>
  <div class="cogx-startup-entry-row flex flex-wrap items-center gap-2">
    <Select
      :model-value="entry.workspace_id"
      :disabled="disabled === true || workspaces.length === 0"
      @update:model-value="onWorkspaceChange"
    >
      <SelectTrigger size="sm" class="cogx-startup-entry-row__workspace w-40">
        <SelectValue :placeholder="t('globalStartup.entryWorkspace')" />
      </SelectTrigger>
      <SelectContent>
        <SelectItem
          v-for="workspace in workspaces"
          :key="workspace.workspace_id"
          :value="workspace.workspace_id"
        >
          {{ workspace.name }}
        </SelectItem>
      </SelectContent>
    </Select>
    <Select
      :model-value="selectedTargetValue"
      :disabled="disabled === true || loading || entry.workspace_id.length === 0"
      @update:model-value="onTargetChange"
    >
      <SelectTrigger size="sm" class="cogx-startup-entry-row__target w-56">
        <Spinner v-if="loading" class="size-3.5" />
        <SelectValue :placeholder="targetPlaceholder" />
      </SelectTrigger>
      <SelectContent>
        <SelectItem :value="NO_TARGET_VALUE">{{
          t("globalStartup.entryOnlyWorkspace")
        }}</SelectItem>
        <SelectItem
          v-for="plugin in plugins"
          :key="plugin.plugin_id"
          :value="`plugin:${plugin.plugin_id}`"
        >
          {{ plugin.title }}
        </SelectItem>
        <SelectItem
          v-for="preset in presets"
          :key="preset.preset_id"
          :value="`preset:${preset.preset_id}`"
        >
          {{ t("wallpaperMode.kindPreset") }} · {{ preset.name }}
        </SelectItem>
      </SelectContent>
    </Select>
    <label
      class="cogx-startup-entry-row__enabled flex items-center gap-1.5 text-xs text-muted-foreground"
    >
      <Checkbox
        :model-value="entry.enabled"
        :disabled="disabled === true"
        @update:model-value="toggleEnabled($event === true)"
      />
      <span>{{ t("globalStartup.entryEnabled") }}</span>
    </label>
    <Button
      variant="ghost"
      size="icon-sm"
      bem="cogx-startup-entry-row__remove-button"
      :disabled="disabled === true"
      :title="t('globalStartup.entryRemove')"
      :aria-label="t('globalStartup.entryRemove')"
      @click="emit('remove')"
    >
      <PhX class="size-3.5" aria-hidden="true" />
    </Button>
    <p v-if="loadError !== null" class="w-full text-xs text-destructive">{{ loadError }}</p>
  </div>
</template>
