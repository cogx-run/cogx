<script setup lang="ts">
// 壁纸目标选择：两个并列选择框，先选工作区（默认排序第一个），再选该工作区可用的插件或分屏预设。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { WallpaperSlotTarget } from "@cogx/shared/types/WallpaperSlotTarget";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Spinner } from "@src/components/ui/spinner";

const props = defineProps<{
  modelValue: WallpaperSlotTarget | null;
  workspaces: WorkspaceView[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  select: [target: WallpaperSlotTarget | null];
}>();

// SelectItem 不接受空字符串 value；清空选择用固定哨兵值占位。
const NO_TARGET_VALUE = "__none__";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const activeWorkspaceId = ref<string>(initialWorkspaceId());
const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const loading = ref(false);
const loadError = ref<string | null>(null);
let loadToken = 0;

// 初始工作区：已选目标所属工作区优先，否则取列表第一个工作区。
function initialWorkspaceId(): string {
  const targetWorkspace = props.modelValue?.workspace_id;
  if (
    targetWorkspace !== undefined &&
    props.workspaces.some((workspace) => workspace.workspace_id === targetWorkspace)
  ) {
    return targetWorkspace;
  }
  return props.workspaces[0]?.workspace_id ?? "";
}

const selectedValue = computed<string | undefined>(() => {
  const target = props.modelValue;
  if (target === null || target.workspace_id !== activeWorkspaceId.value) {
    return undefined;
  }
  return `${target.kind}:${target.target_id}`;
});

const targetPlaceholder = computed<string>(() =>
  loading.value ? t("wallpaperMode.loadingTargets") : t("wallpaperMode.pickTarget"),
);

// 加载指定工作区可用的插件与分屏预设。
async function loadWorkspaceTargets(workspaceId: string): Promise<void> {
  loadToken += 1;
  const current = loadToken;
  loading.value = true;
  loadError.value = null;
  plugins.value = [];
  presets.value = [];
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
    presets.value = presetResult.items;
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
  activeWorkspaceId.value = String(value ?? "");
}

function onTargetChange(value: unknown): void {
  const next = String(value ?? "");
  if (next === NO_TARGET_VALUE) {
    if (props.modelValue !== null) {
      emit("select", null);
    }
    return;
  }
  if (activeWorkspaceId.value.length === 0) {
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
  emit("select", {
    workspace_id: activeWorkspaceId.value,
    kind,
    target_id: targetId,
  });
}

watch(
  () => props.workspaces,
  (next) => {
    const exists = next.some((workspace) => workspace.workspace_id === activeWorkspaceId.value);
    if (exists) {
      return;
    }
    const targetWorkspace = props.modelValue?.workspace_id;
    if (
      targetWorkspace !== undefined &&
      next.some((workspace) => workspace.workspace_id === targetWorkspace)
    ) {
      activeWorkspaceId.value = targetWorkspace;
      return;
    }
    activeWorkspaceId.value = next[0]?.workspace_id ?? "";
  },
  { immediate: true },
);

watch(
  () => props.modelValue?.workspace_id,
  (next) => {
    if (
      next !== undefined &&
      next !== activeWorkspaceId.value &&
      props.workspaces.some((workspace) => workspace.workspace_id === next)
    ) {
      activeWorkspaceId.value = next;
    }
  },
);

watch(
  activeWorkspaceId,
  (workspaceId) => {
    if (workspaceId.length === 0) {
      loadToken += 1;
      plugins.value = [];
      presets.value = [];
      loading.value = false;
      return;
    }
    void loadWorkspaceTargets(workspaceId);
  },
  { immediate: true },
);
</script>

<template>
  <div class="cogx-wallpaper-picker flex flex-wrap items-center gap-2">
    <Select
      :model-value="activeWorkspaceId"
      :disabled="disabled === true || workspaces.length === 0"
      @update:model-value="onWorkspaceChange"
    >
      <SelectTrigger size="sm" class="cogx-wallpaper-picker__workspace w-40">
        <SelectValue :placeholder="t('wallpaperMode.pickWorkspace')" />
      </SelectTrigger>
      <SelectContent>
        <SelectItem v-if="workspaces.length === 0" value="__empty__" disabled>
          {{ t("common.noOptions") }}
        </SelectItem>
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
      :model-value="selectedValue"
      :disabled="disabled === true || loading || activeWorkspaceId.length === 0"
      @update:model-value="onTargetChange"
    >
      <SelectTrigger size="sm" class="cogx-wallpaper-picker__target w-56">
        <Spinner v-if="loading" class="cogx-wallpaper-picker__spinner size-3.5" />
        <SelectValue :placeholder="targetPlaceholder" />
      </SelectTrigger>
      <SelectContent>
        <SelectItem :value="NO_TARGET_VALUE">{{ t("wallpaperMode.clearTarget") }}</SelectItem>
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
    <p
      v-if="loadError !== null"
      class="cogx-wallpaper-picker__error w-full text-xs text-destructive"
    >
      {{ loadError }}
    </p>
  </div>
</template>
