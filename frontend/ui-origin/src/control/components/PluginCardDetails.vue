<script setup lang="ts">
// 插件卡片展开区：配置表单、外观开关、克隆/源码/删除操作与授权编辑。

import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import PermissionEditorHost from "@src/control/components/PermissionEditorHost.vue";
import PluginConfigForm from "@src/control/components/PluginConfigForm.vue";
import type { PluginViewModel } from "@src/ui/plugin-model";

defineProps<{
  plugin: PluginViewModel;
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  cloneWithData: boolean;
  workspaceId: string;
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

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginViewModel): boolean {
  return plugin.source === "built-in";
}

// 只有工作区私有插件允许删除与查看源码。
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
    @save="onSaveConfig"
  />
  <div class="flex flex-col gap-1.5 rounded border border-slate-200 bg-white p-3">
    <label
      v-if="plugin.favorited && !isBuiltIn(plugin)"
      class="flex items-center gap-1.5 text-[11px] text-slate-600"
    >
      <input
        type="checkbox"
        :checked="plugin.auto_reload"
        @change="emit('auto-reload', ($event.target as HTMLInputElement).checked)"
      />
      {{ t("workspacePlugins.autoReload") }}
    </label>
    <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
      <input
        type="checkbox"
        :checked="plugin.navbar"
        @change="emit('navbar', ($event.target as HTMLInputElement).checked)"
      />
      {{ t("workspacePlugins.navbar") }}
    </label>
    <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
      <input
        type="checkbox"
        :checked="plugin.open_with_workspace"
        @change="emit('open-with-workspace', ($event.target as HTMLInputElement).checked)"
      />
      {{ t("workspacePlugins.openWithWorkspace") }}
    </label>
    <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
      <span>{{ t("workspacePlugins.defaultMode") }}</span>
      <select
        class="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px]"
        :value="plugin.default_mode"
        :disabled="plugin.is_weblet"
        @change="emit('default-mode', ($event.target as HTMLSelectElement).value)"
      >
        <option value="dock" :disabled="plugin.is_weblet">
          {{ t("workspacePlugins.modeDock") }}
        </option>
        <option value="solo">{{ t("workspacePlugins.modeSolo") }}</option>
      </select>
    </label>
    <label v-if="!isBuiltIn(plugin)" class="flex items-center gap-1.5 text-[11px] text-slate-600">
      <input
        type="checkbox"
        :checked="cloneWithData"
        @change="emit('clone-with-data', ($event.target as HTMLInputElement).checked)"
      />
      {{ t("workspacePlugins.cloneWithData") }}
    </label>
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        v-if="!isBuiltIn(plugin)"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="emit('clone')"
      >
        {{ t("workspacePlugins.clone") }}
      </button>
      <button
        v-if="isPrivate(plugin)"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="emit('source-dir')"
      >
        {{ t("workspacePlugins.viewSource") }}
      </button>
      <button
        v-if="isPrivate(plugin) && !plugin.running"
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="emit('delete')"
      >
        {{ t("workspacePlugins.delete") }}
      </button>
    </div>
  </div>
  <div data-plugin-section="permissions">
    <PermissionEditorHost
      v-if="workspaceId.length > 0"
      :workspace-id="workspaceId"
      :plugin-id="plugin.plugin_id"
    />
  </div>
</template>
