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
  "ask-clone": [];
  "source-dir": [];
  delete: [];
}>();

const { t } = useI18n();
const store = useControlStore();
const api = store.client.api;

const appearance = ref<SoloWindowState | null>(null);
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
    return;
  }
  appearanceError.value = null;
  try {
    const result = await api.plugin.appearance.get({
      workspace_id: props.workspaceId,
      plugin_id: props.plugin.plugin_id,
    });
    appearance.value = result.state;
  } catch (error) {
    appearanceError.value = errorMessage(error);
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
  <div class="grid gap-2 rounded-lg border border-border/70 bg-muted/20 p-3 sm:grid-cols-2">
    <div class="flex items-center justify-between gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.autoReload") }}
      </Label>
      <Switch
        :model-value="plugin.auto_reload"
        :disabled="busy || !plugin.favorited || isBuiltIn(plugin)"
        @update:model-value="emit('auto-reload', $event === true)"
      />
    </div>
    <div class="flex items-center justify-between gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.openWithWorkspace") }}
      </Label>
      <Switch
        :model-value="plugin.open_with_workspace"
        :disabled="busy"
        @update:model-value="emit('open-with-workspace', $event === true)"
      />
    </div>
    <div class="flex items-center justify-between gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.navbar") }}
      </Label>
      <Switch
        :model-value="plugin.navbar"
        :disabled="busy"
        @update:model-value="emit('navbar', $event === true)"
      />
    </div>
    <div class="flex flex-col gap-1.5">
      <span class="text-xs font-normal text-muted-foreground">
        {{ t("workspacePlugins.defaultMode") }}
      </span>
      <RadioGroup
        :model-value="plugin.default_mode"
        class="flex flex-wrap items-center gap-3"
        :disabled="busy || plugin.is_weblet"
        @update:model-value="(value) => emit('default-mode', String(value))"
      >
        <div class="flex items-center gap-1.5">
          <RadioGroupItem
            :id="`cogx-mode-dock-${plugin.plugin_id}`"
            value="dock"
            :disabled="plugin.is_weblet"
          />
          <Label :for="`cogx-mode-dock-${plugin.plugin_id}`" class="text-xs font-normal">
            {{ t("workspacePlugins.modeDock") }}
          </Label>
        </div>
        <div class="flex items-center gap-1.5">
          <RadioGroupItem :id="`cogx-mode-solo-${plugin.plugin_id}`" value="solo" />
          <Label :for="`cogx-mode-solo-${plugin.plugin_id}`" class="text-xs font-normal">
            {{ t("workspacePlugins.modeSolo") }}
          </Label>
        </div>
      </RadioGroup>
    </div>
  </div>

  <div
    v-if="plugin.default_mode === 'solo' && appearance !== null"
    class="grid gap-2 rounded-lg border border-border/70 bg-muted/20 p-3 sm:grid-cols-3"
  >
    <div class="flex items-center justify-between gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspaceRunning.alwaysOnTop") }}
      </Label>
      <Switch
        :model-value="appearance.always_on_top"
        :disabled="appearanceBusy"
        @update:model-value="updateAppearance('always_on_top', $event === true)"
      />
    </div>
    <div class="flex items-center justify-between gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspaceRunning.titlebar") }}
      </Label>
      <Switch
        :model-value="plugin.is_weblet ? true : appearance.titlebar"
        :disabled="appearanceBusy || plugin.is_weblet"
        @update:model-value="updateAppearance('titlebar', $event === true)"
      />
    </div>
    <div class="flex items-center justify-between gap-2">
      <Label class="text-xs font-normal text-muted-foreground">
        {{ t("workspaceRunning.transparent") }}
      </Label>
      <Switch
        :model-value="plugin.is_weblet ? false : appearance.transparent"
        :disabled="appearanceBusy || plugin.is_weblet"
        @update:model-value="updateAppearance('transparent', $event === true)"
      />
    </div>
    <p v-if="appearanceError !== null" class="text-xs text-destructive sm:col-span-3">
      {{ appearanceError }}
    </p>
  </div>

  <div class="flex flex-wrap items-center gap-2">
    <Button v-if="!isBuiltIn(plugin)" variant="outline" size="sm" @click="emit('ask-clone')">
      {{ t("workspacePlugins.clone") }}
    </Button>
    <Button v-if="isPrivate(plugin)" variant="outline" size="sm" @click="emit('source-dir')">
      {{ t("workspacePlugins.viewSource") }}
    </Button>
    <Button
      v-if="isPrivate(plugin) && !plugin.running"
      variant="destructive"
      size="sm"
      @click="emit('delete')"
    >
      {{ t("workspacePlugins.delete") }}
    </Button>
  </div>
  <div data-plugin-section="permissions">
    <PermissionEditor v-if="workspaceId.length > 0" :workspace-id="workspaceId" :plugin="plugin" />
  </div>
</template>
