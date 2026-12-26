<script setup lang="ts">
// 作品卡片展开区：配置表单、外观开关、克隆/源码/删除操作与授权编辑。

import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import PermissionEditor from "@src/control/components/PermissionEditor.vue";
import PluginConfigForm from "@src/control/components/PluginConfigForm.vue";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import type { PluginViewModel } from "@src/ui/plugin-model";

defineProps<{
  plugin: PluginViewModel;
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  cloneWithData: boolean;
  workspaceId: string;
  busy?: boolean;
}>();

const emit = defineEmits<{
  "save-config": [payload: { key: string; value: JsonValue }];
  "auto-reload": [enabled: boolean];
  navbar: [value: boolean];
  "open-with-workspace": [value: boolean];
  "default-mode": [mode: string];
  "clone-with-data": [checked: boolean];
  clone: [];
  "source-dir": [];
  delete: [];
}>();

const { t } = useI18n();

// 内置作品来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginViewModel): boolean {
  return plugin.source === "built-in";
}

// 只有工作区私有作品允许删除与查看源码。
function isPrivate(plugin: PluginViewModel): boolean {
  return plugin.source === "local";
}

// 配置表单保存：把字段键和新值交给父级卡片。
function onSaveConfig(key: string, value: JsonValue): void {
  emit("save-config", { key, value });
}
</script>

<template>
  <PluginConfigForm
    :config="config"
    :schema="schema"
    :configurable="plugin.configurable"
    :busy="busy"
    @save="onSaveConfig"
  />
  <Card class="gap-0 bg-muted/30 py-4">
    <CardContent class="flex flex-col gap-3 px-4">
      <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
        <div v-if="plugin.favorited && !isBuiltIn(plugin)" class="flex items-center gap-2">
          <Checkbox
            id="cogx-plugin-auto-reload"
            :model-value="plugin.auto_reload"
            :disabled="busy"
            @update:model-value="emit('auto-reload', $event === true)"
          />
          <Label
            for="cogx-plugin-auto-reload"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspacePlugins.autoReload") }}
          </Label>
        </div>
        <div class="flex items-center gap-2">
          <Checkbox
            id="cogx-plugin-navbar"
            :model-value="plugin.navbar"
            :disabled="busy"
            @update:model-value="emit('navbar', $event === true)"
          />
          <Label
            for="cogx-plugin-navbar"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspacePlugins.navbar") }}
          </Label>
        </div>
        <div class="flex items-center gap-2">
          <Checkbox
            id="cogx-plugin-open-with-workspace"
            :model-value="plugin.open_with_workspace"
            :disabled="busy"
            @update:model-value="emit('open-with-workspace', $event === true)"
          />
          <Label
            for="cogx-plugin-open-with-workspace"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspacePlugins.openWithWorkspace") }}
          </Label>
        </div>
        <div class="flex items-center gap-2">
          <span class="text-sm text-muted-foreground">{{ t("workspacePlugins.defaultMode") }}</span>
          <Select
            :model-value="plugin.default_mode"
            :disabled="plugin.is_weblet || busy"
            @update:model-value="(value) => emit('default-mode', String(value))"
          >
            <SelectTrigger class="h-8 w-32">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="dock" :disabled="plugin.is_weblet">
                {{ t("workspacePlugins.modeDock") }}
              </SelectItem>
              <SelectItem value="solo">{{ t("workspacePlugins.modeSolo") }}</SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div v-if="!isBuiltIn(plugin)" class="flex items-center gap-2">
          <Checkbox
            id="cogx-plugin-clone-data"
            :model-value="cloneWithData"
            :disabled="busy"
            @update:model-value="emit('clone-with-data', $event === true)"
          />
          <Label
            for="cogx-plugin-clone-data"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspacePlugins.cloneWithData") }}
          </Label>
        </div>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          v-if="!isBuiltIn(plugin)"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="emit('clone')"
        >
          {{ t("workspacePlugins.clone") }}
        </Button>
        <Button
          v-if="isPrivate(plugin)"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="emit('source-dir')"
        >
          {{ t("workspacePlugins.viewSource") }}
        </Button>
        <Button
          v-if="isPrivate(plugin) && !plugin.running"
          variant="destructive"
          size="sm"
          :disabled="busy"
          @click="emit('delete')"
        >
          {{ t("workspacePlugins.delete") }}
        </Button>
      </div>
    </CardContent>
  </Card>
  <div data-plugin-section="permissions">
    <PermissionEditor
      v-if="workspaceId.length > 0"
      :workspace-id="workspaceId"
      :plugin-id="plugin.plugin_id"
    />
  </div>
</template>
