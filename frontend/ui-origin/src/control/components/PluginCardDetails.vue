<script setup lang="ts">
// 插件卡片展开区：开关类偏好、默认运行模式与 Solo 外观选项、权限配额摘要与克隆/源码/删除操作。

import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import PermissionEditor from "@src/control/components/PermissionEditor.vue";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { Button } from "@src/components/ui/button";
import { Label } from "@src/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@src/components/ui/radio-group";
import { Switch } from "@src/components/ui/switch";
import type { PluginViewModel } from "@src/ui/plugin-model";

const props = defineProps<{
  plugin: PluginViewModel;
  workspaceId: string;
  busy?: boolean;
}>();

const emit = defineEmits<{
  "auto-reload": [enabled: boolean];
  navbar: [value: boolean];
  "open-with-workspace": [value: boolean];
  "default-mode": [mode: string];
  "source-dir": [];
  delete: [];
}>();

const { t } = useI18n();
const store = useControlStore();
const api = store.client.api;

const appearance = ref<SoloWindowState | null>(null);
const appearanceLoading = ref(true);
const appearanceBusy = ref(false);
const appearanceError = ref<string | null>(null);

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginViewModel): boolean {
  return plugin.source === "built-in";
}

// 只有工作区私有插件允许删除与查看源码。
function isPrivate(plugin: PluginViewModel): boolean {
  return plugin.source === "local";
}

// 读取 Solo 窗口外观设置；仅默认模式为 Solo 时需要。
async function loadAppearance(): Promise<void> {
  if (props.plugin.default_mode !== "solo" || props.workspaceId.length === 0) {
    appearance.value = null;
    appearanceLoading.value = false;
    return;
  }
  appearanceLoading.value = true;
  appearanceError.value = null;
  try {
    const result = await api.plugin.appearance.get({
      workspace_id: props.workspaceId,
      plugin_id: props.plugin.plugin_id,
    });
    appearance.value = result.state;
  } catch (error) {
    appearanceError.value = errorMessage(error);
  } finally {
    appearanceLoading.value = false;
  }
}

// 更新 Solo 窗口外观：Weblet 强制系统标题栏且固定不透明。
async function updateAppearance(
  field: "always_on_top" | "transparent" | "titlebar",
  value: boolean,
): Promise<void> {
  if (appearanceBusy.value || props.workspaceId.length === 0) {
    return;
  }
  if ((field === "titlebar" || field === "transparent") && props.plugin.is_weblet) {
    return;
  }
  appearanceBusy.value = true;
  appearanceError.value = null;
  try {
    const result = await api.plugin.appearance.set({
      workspace_id: props.workspaceId,
      plugin_id: props.plugin.plugin_id,
      [field]: value,
    });
    appearance.value = result.state;
  } catch (error) {
    appearanceError.value = errorMessage(error);
  } finally {
    appearanceBusy.value = false;
  }
}

watch(
  () => [props.workspaceId, props.plugin.plugin_id, props.plugin.default_mode] as const,
  () => {
    void loadAppearance();
  },
  { immediate: true },
);
</script>

<template>
  <div
    class="cogx-plugin-card-details cogx-plugin-card-details__preferences flex flex-wrap items-center gap-x-10 gap-y-3 rounded-lg border border-border/70 bg-muted/20 p-3"
  >
    <div class="cogx-plugin-card-details__switch-row flex items-center gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.autoReload") }}
      </Label>
      <Switch
        :model-value="plugin.auto_reload"
        :disabled="busy || !plugin.favorited || isBuiltIn(plugin)"
        @update:model-value="emit('auto-reload', $event === true)"
      />
    </div>
    <div class="cogx-plugin-card-details__switch-row flex items-center gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.openWithWorkspace") }}
      </Label>
      <Switch
        :model-value="plugin.open_with_workspace"
        :disabled="busy"
        @update:model-value="emit('open-with-workspace', $event === true)"
      />
    </div>
    <div class="cogx-plugin-card-details__switch-row flex items-center gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.navbar") }}
      </Label>
      <Switch
        :model-value="plugin.navbar"
        :disabled="busy"
        @update:model-value="emit('navbar', $event === true)"
      />
    </div>
    <div class="cogx-plugin-card-details__mode-row flex flex-wrap items-center gap-2">
      <span class="cogx-plugin-card-details__mode-label text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.defaultMode") }}
      </span>
      <RadioGroup
        :model-value="plugin.default_mode"
        class="flex flex-wrap items-center gap-3"
        :disabled="busy || plugin.is_weblet"
        @update:model-value="(value) => emit('default-mode', String(value))"
      >
        <div class="cogx-plugin-card-details__mode-option flex items-center gap-1.5">
          <RadioGroupItem
            :id="`cogx-mode-dock-${plugin.plugin_id}`"
            value="dock"
            :disabled="plugin.is_weblet"
          />
          <Label :for="`cogx-mode-dock-${plugin.plugin_id}`" class="text-xs font-normal">
            {{ t("workspacePlugins.modeDock") }}
          </Label>
        </div>
        <div class="cogx-plugin-card-details__mode-option flex items-center gap-1.5">
          <RadioGroupItem :id="`cogx-mode-solo-${plugin.plugin_id}`" value="solo" />
          <Label :for="`cogx-mode-solo-${plugin.plugin_id}`" class="text-xs font-normal">
            {{ t("workspacePlugins.modeSolo") }}
          </Label>
        </div>
      </RadioGroup>
    </div>
  </div>

  <div
    v-if="plugin.default_mode === 'solo'"
    class="cogx-plugin-card-details__appearance flex flex-wrap items-center gap-x-10 gap-y-3 rounded-lg border border-border/70 bg-muted/20 p-3"
  >
    <div class="cogx-plugin-card-details__switch-row flex items-center gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspaceRunning.alwaysOnTop") }}
      </Label>
      <Switch
        :model-value="appearance?.always_on_top ?? false"
        :disabled="appearanceLoading || appearanceBusy"
        @update:model-value="updateAppearance('always_on_top', $event === true)"
      />
    </div>
    <div class="cogx-plugin-card-details__switch-row flex items-center gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspaceRunning.titlebar") }}
      </Label>
      <Switch
        :model-value="plugin.is_weblet ? true : (appearance?.titlebar ?? true)"
        :disabled="appearanceLoading || appearanceBusy || plugin.is_weblet"
        @update:model-value="updateAppearance('titlebar', $event === true)"
      />
    </div>
    <div class="cogx-plugin-card-details__switch-row flex items-center gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspaceRunning.transparent") }}
      </Label>
      <Switch
        :model-value="plugin.is_weblet ? false : (appearance?.transparent ?? false)"
        :disabled="appearanceLoading || appearanceBusy || plugin.is_weblet"
        @update:model-value="updateAppearance('transparent', $event === true)"
      />
    </div>
    <p
      v-if="appearanceError !== null"
      class="cogx-plugin-card-details__error w-full text-xs text-destructive"
    >
      {{ appearanceError }}
    </p>
  </div>

  <div
    v-if="isPrivate(plugin)"
    class="cogx-plugin-card-details__actions flex flex-wrap items-center gap-2"
  >
    <Button
      variant="outline"
      size="sm"
      bem="cogx-plugin-card-details__source-button"
      @click="emit('source-dir')"
    >
      {{ t("workspacePlugins.viewSource") }}
    </Button>
    <Button
      v-if="!plugin.running"
      variant="destructive"
      size="sm"
      bem="cogx-plugin-card-details__delete-button"
      @click="emit('delete')"
    >
      {{ t("workspacePlugins.delete") }}
    </Button>
  </div>
  <div class="cogx-plugin-card-details__permissions" data-plugin-section="permissions">
    <PermissionEditor v-if="workspaceId.length > 0" :workspace-id="workspaceId" :plugin="plugin" />
  </div>
</template>
