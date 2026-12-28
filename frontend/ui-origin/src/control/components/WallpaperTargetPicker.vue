<script setup lang="ts">
// 壁纸目标级联选择：同一个下拉框先选工作区，再选该工作区的插件或场景预设。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { WallpaperSlotTarget } from "@cogx/shared/types/WallpaperSlotTarget";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { Button } from "@src/components/ui/button";

const props = defineProps<{
  modelValue: WallpaperSlotTarget | null;
  workspaces: WorkspaceView[];
  label?: string;
  disabled?: boolean;
}>();

const emit = defineEmits<{
  select: [target: WallpaperSlotTarget | null];
}>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const open = ref(false);
const activeWorkspaceId = ref<string | null>(null);
const plugins = ref<PluginViewModel[]>([]);
const presets = ref<PresetView[]>([]);
const loading = ref(false);
const loadError = ref<string | null>(null);
let loadToken = 0;

const selectedWorkspaceName = computed<string>(() => {
  const target = props.modelValue;
  if (target === null) {
    return "";
  }
  for (const workspace of props.workspaces) {
    if (workspace.workspace_id === target.workspace_id) {
      return workspace.name;
    }
  }
  return target.workspace_id;
});

const triggerLabel = computed<string>(() => {
  if (props.modelValue === null) {
    return t("wallpaperMode.pickTarget");
  }
  if (props.label !== undefined && props.label.length > 0) {
    return props.label;
  }
  const kindKey =
    props.modelValue.kind === "preset" ? "wallpaperMode.kindPreset" : "wallpaperMode.kindPlugin";
  return `${selectedWorkspaceName.value} / ${t(kindKey)} · ${props.modelValue.target_id}`;
});

// 加载指定工作区的可选插件与场景预设。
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

function toggle(): void {
  if (props.disabled === true) {
    return;
  }
  open.value = !open.value;
  if (!open.value) {
    return;
  }
  const preferred = props.modelValue?.workspace_id ?? props.workspaces[0]?.workspace_id ?? null;
  activeWorkspaceId.value = preferred;
  if (preferred !== null) {
    void loadWorkspaceTargets(preferred);
  }
}

function chooseWorkspace(workspaceId: string): void {
  activeWorkspaceId.value = workspaceId;
  void loadWorkspaceTargets(workspaceId);
}

function chooseTarget(kind: "plugin" | "preset", targetId: string): void {
  if (activeWorkspaceId.value === null) {
    return;
  }
  emit("select", {
    workspace_id: activeWorkspaceId.value,
    kind,
    target_id: targetId,
  });
  open.value = false;
}

function clearTarget(): void {
  emit("select", null);
  open.value = false;
}

watch(
  () => props.workspaces,
  (next) => {
    if (open.value && activeWorkspaceId.value === null && next.length > 0) {
      chooseWorkspace(next[0]?.workspace_id ?? "");
    }
  },
);
</script>

<template>
  <div class="cogx-wallpaper-picker relative inline-block text-left">
    <Button
      variant="outline"
      size="sm"
      bem="cogx-wallpaper-picker__trigger"
      :disabled="disabled === true"
      @click="toggle"
    >
      <span class="cogx-wallpaper-picker__label truncate">{{ triggerLabel }}</span>
    </Button>
    <template v-if="open">
      <div class="cogx-wallpaper-picker__backdrop fixed inset-0 z-40" @click="open = false"></div>
      <div
        class="cogx-wallpaper-picker__panel absolute right-0 z-50 mt-1 flex w-[360px] overflow-hidden rounded-md border border-border bg-popover shadow-md"
      >
        <div
          class="cogx-wallpaper-picker__workspaces flex max-h-72 w-36 flex-col overflow-y-auto border-r border-border p-1"
        >
          <span class="cogx-wallpaper-picker__column-title px-2 py-1 text-xs text-muted-foreground">
            {{ t("wallpaperMode.pickWorkspace") }}
          </span>
          <button
            v-for="workspace in workspaces"
            :key="workspace.workspace_id"
            type="button"
            class="cogx-wallpaper-picker__workspace cogx-hover--subtle truncate rounded px-2 py-1.5 text-left text-xs"
            :class="
              workspace.workspace_id === activeWorkspaceId
                ? 'cogx-wallpaper-picker__workspace--active bg-accent text-accent-foreground'
                : ''
            "
            @click="chooseWorkspace(workspace.workspace_id)"
          >
            {{ workspace.name }}
          </button>
        </div>
        <div
          class="cogx-wallpaper-picker__targets flex max-h-72 min-w-0 flex-1 flex-col overflow-y-auto p-1"
        >
          <span class="cogx-wallpaper-picker__column-title px-2 py-1 text-xs text-muted-foreground">
            {{ t("wallpaperMode.pickTarget") }}
          </span>
          <p
            v-if="loadError !== null"
            class="cogx-wallpaper-picker__error px-2 py-1 text-xs text-destructive"
          >
            {{ loadError }}
          </p>
          <p
            v-else-if="loading"
            class="cogx-wallpaper-picker__loading px-2 py-1 text-xs text-muted-foreground"
          >
            ...
          </p>
          <template v-else>
            <button
              type="button"
              class="cogx-wallpaper-picker__clear cogx-hover--subtle rounded px-2 py-1.5 text-left text-xs text-muted-foreground"
              @click="clearTarget"
            >
              {{ t("wallpaperMode.clearTarget") }}
            </button>
            <template v-if="plugins.length > 0">
              <span
                class="cogx-wallpaper-picker__group px-2 pt-1.5 text-xs font-medium text-muted-foreground"
              >
                {{ t("wallpaperMode.groupPlugins") }}
              </span>
              <button
                v-for="plugin in plugins"
                :key="plugin.plugin_id"
                type="button"
                class="cogx-wallpaper-picker__target cogx-hover--subtle truncate rounded px-2 py-1.5 text-left text-xs"
                :class="
                  modelValue?.kind === 'plugin' &&
                  modelValue?.workspace_id === activeWorkspaceId &&
                  modelValue?.target_id === plugin.plugin_id
                    ? 'bg-accent text-accent-foreground'
                    : ''
                "
                @click="chooseTarget('plugin', plugin.plugin_id)"
              >
                {{ plugin.title }}
              </button>
            </template>
            <template v-if="presets.length > 0">
              <span
                class="cogx-wallpaper-picker__group px-2 pt-1.5 text-xs font-medium text-muted-foreground"
              >
                {{ t("wallpaperMode.groupPresets") }}
              </span>
              <button
                v-for="preset in presets"
                :key="preset.preset_id"
                type="button"
                class="cogx-wallpaper-picker__target cogx-hover--subtle truncate rounded px-2 py-1.5 text-left text-xs"
                :class="
                  modelValue?.kind === 'preset' &&
                  modelValue?.workspace_id === activeWorkspaceId &&
                  modelValue?.target_id === preset.preset_id
                    ? 'bg-accent text-accent-foreground'
                    : ''
                "
                @click="chooseTarget('preset', preset.preset_id)"
              >
                {{ preset.name }}
              </button>
            </template>
            <p
              v-if="plugins.length === 0 && presets.length === 0"
              class="cogx-wallpaper-picker__empty px-2 py-1 text-xs text-muted-foreground"
            >
              {{ t("wallpaperMode.noTarget") }}
            </p>
          </template>
        </div>
      </div>
    </template>
  </div>
</template>
