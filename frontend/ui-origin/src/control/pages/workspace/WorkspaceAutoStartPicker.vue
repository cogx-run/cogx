<script setup lang="ts">
// 随工作区主窗启动多选下拉框：选择当前工作区的插件或分屏预设。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { StartupTarget } from "@cogx/shared/types/StartupTarget";
import type { StartupTargetKind } from "@cogx/shared/types/StartupTargetKind";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { Button } from "@src/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";

const props = defineProps<{
  workspaceId: string;
  modelValue: StartupTarget[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: StartupTarget[]];
}>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const loading = ref(false);
const loadError = ref<string | null>(null);
let loadToken = 0;

function targetKey(target: StartupTarget): string {
  return `${target.kind}:${target.target_id}`;
}

const selectedKeys = computed(() => new Set(props.modelValue.map(targetKey)));

const summary = computed(() => {
  if (props.modelValue.length === 0) {
    return t("workspacePrefs.autoStartNone");
  }
  return t("workspacePrefs.autoStartCount", { count: props.modelValue.length });
});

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

function toggleTarget(kind: StartupTargetKind, targetId: string): void {
  const key = `${kind}:${targetId}`;
  if (selectedKeys.value.has(key)) {
    emit(
      "update:modelValue",
      props.modelValue.filter((item) => targetKey(item) !== key),
    );
    return;
  }
  emit("update:modelValue", [...props.modelValue, { kind, target_id: targetId }]);
}

watch(
  () => props.workspaceId,
  (workspaceId) => {
    void loadTargets(workspaceId);
  },
  { immediate: true },
);
</script>

<template>
  <div class="cogx-workspace-auto-start-picker flex flex-col items-end gap-1">
    <DropdownMenu>
      <DropdownMenuTrigger as-child>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-workspace-auto-start-picker__trigger"
          class="w-64 justify-between"
          :disabled="disabled === true || loading"
        >
          <span class="truncate">{{ summary }}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" class="max-h-72 min-w-64 overflow-y-auto">
        <DropdownMenuItem
          v-for="plugin in plugins"
          :key="`plugin:${plugin.plugin_id}`"
          @select.prevent="toggleTarget('plugin', plugin.plugin_id)"
        >
          <span class="w-4 text-center text-xs">
            {{ selectedKeys.has(`plugin:${plugin.plugin_id}`) ? "✓" : "" }}
          </span>
          <span class="truncate">{{ plugin.title }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem
          v-for="preset in presets"
          :key="`preset:${preset.preset_id}`"
          @select.prevent="toggleTarget('preset', preset.preset_id)"
        >
          <span class="w-4 text-center text-xs">
            {{ selectedKeys.has(`preset:${preset.preset_id}`) ? "✓" : "" }}
          </span>
          <span class="truncate"> {{ t("wallpaperMode.kindPreset") }} · {{ preset.name }} </span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="plugins.length === 0 && presets.length === 0" disabled>
          {{ t("workspacePrefs.autoStartEmpty") }}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
    <p v-if="loadError !== null" class="text-xs text-destructive">{{ loadError }}</p>
  </div>
</template>
