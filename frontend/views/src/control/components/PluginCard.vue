<script setup lang="ts">
// 单张插件卡片：图标/占用/权限标签、展开后的配置表单、外观开关与授权区。
// 所有操作通过 emit 交给页面执行，卡片自身不直接调用宿主 API。

import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginView } from "@shared/types/PluginView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import PermissionEditorHost from "@src/control/components/PermissionEditorHost.vue";
import PluginConfigForm from "@src/control/components/PluginConfigForm.vue";
import { formatBytes } from "@src/ui/format";
import { hashTextIconColor, textIconInitial } from "@src/ui/icon";

const props = defineProps<{
  plugin: PluginView;
  expanded: boolean;
  highlighted: boolean;
  cloneWithData: boolean;
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  workspaceId: string;
}>();

const emit = defineEmits<{
  toggle: [];
  favorite: [];
  "set-enabled": [enabled: boolean];
  open: [];
  close: [];
  readme: [];
  "auto-reload": [enabled: boolean];
  navbar: [value: boolean];
  "open-with-workspace": [value: boolean];
  "default-mode": [mode: string];
  "clone-with-data": [checked: boolean];
  clone: [];
  "source-dir": [];
  delete: [];
  "save-config": [payload: { key: string; value: JsonValue }];
}>();

const { t } = useI18n();

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginView): boolean {
  return plugin.source === "built-in";
}

// 只有工作区私有插件允许删除与查看源码。
function isPrivate(plugin: PluginView): boolean {
  return plugin.source === "local";
}

function toggleExpand(plugin: PluginView): void {
  void plugin;
  emit("toggle");
}

function setFavorite(plugin: PluginView): void {
  void plugin;
  emit("favorite");
}

function setEnabled(plugin: PluginView, enabled: boolean): void {
  void plugin;
  emit("set-enabled", enabled);
}

function open(plugin: PluginView): void {
  void plugin;
  emit("open");
}

function close(plugin: PluginView): void {
  void plugin;
  emit("close");
}

function openReadme(plugin: PluginView): void {
  void plugin;
  emit("readme");
}

function setAutoReload(plugin: PluginView, enabled: boolean): void {
  void plugin;
  emit("auto-reload", enabled);
}

function setNavbar(plugin: PluginView, navbar: boolean): void {
  void plugin;
  emit("navbar", navbar);
}

function setOpenWithWorkspace(plugin: PluginView, next: boolean): void {
  void plugin;
  emit("open-with-workspace", next);
}

function setDefaultMode(plugin: PluginView, next: string): void {
  void plugin;
  emit("default-mode", next);
}

function setCloneWithData(pluginId: string, checked: boolean): void {
  void pluginId;
  emit("clone-with-data", checked);
}

function clone(plugin: PluginView): void {
  void plugin;
  emit("clone");
}

function openSourceDir(plugin: PluginView): void {
  void plugin;
  emit("source-dir");
}

function deletePlugin(plugin: PluginView): void {
  void plugin;
  emit("delete");
}

// 配置表单保存：把字段键和新值交给页面更新配置。
function onSaveConfig(key: string, value: JsonValue): void {
  emit("save-config", { key, value });
}
</script>

<template>
  <div
    :data-plugin-id="plugin.plugin_id"
    class="flex flex-col gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
    :class="[highlighted ? 'ring-2 ring-sky-400' : '', plugin.installed ? '' : 'opacity-70']"
  >
    <div class="flex flex-wrap items-start justify-between gap-2">
      <button
        type="button"
        class="flex min-w-0 flex-1 items-start gap-2 text-left"
        @click="toggleExpand(plugin)"
      >
        <span
          v-if="plugin.icon_data_url !== null"
          class="flex h-9 w-9 shrink-0 items-center justify-center overflow-hidden rounded bg-white"
        >
          <img :src="plugin.icon_data_url" :alt="plugin.title" class="h-9 w-9 object-cover" />
        </span>
        <span
          v-else
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded text-sm font-semibold text-white"
          :style="{ backgroundColor: hashTextIconColor(plugin.title) }"
        >
          {{ textIconInitial(plugin.title) }}
        </span>
        <span class="min-w-0">
          <span class="block truncate text-xs font-medium text-slate-900">
            {{ plugin.title }}
          </span>
          <span class="block truncate text-[11px] text-slate-500">
            {{ plugin.plugin_id }} · v{{ plugin.version }} · {{ plugin.source }}
          </span>
          <span class="block truncate text-[11px] text-slate-500">
            {{
              t("workspacePlugins.diskUsage", {
                code: formatBytes(plugin.code_bytes),
                data: formatBytes(plugin.data_bytes),
              })
            }}
          </span>
        </span>
      </button>
      <div class="flex shrink-0 flex-wrap items-center gap-1">
        <span
          v-if="!plugin.installed"
          class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600"
        >
          {{ t("workspacePlugins.tagNoCode") }}
        </span>
        <span
          v-if="isBuiltIn(plugin)"
          class="rounded bg-indigo-100 px-1.5 py-0.5 text-[10px] text-indigo-700"
        >
          {{ t("workspacePlugins.tagBuiltIn") }}
        </span>
        <span
          v-if="plugin.authorized_network"
          class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
        >
          {{ t("workspacePlugins.tagNetwork") }}
        </span>
        <span
          v-if="plugin.authorized_workspace"
          class="rounded bg-purple-100 px-1.5 py-0.5 text-[10px] text-purple-700"
        >
          {{ t("workspacePlugins.tagWorkspace") }}
        </span>
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="plugin.favorited ? 'bg-sky-100 text-sky-700' : 'bg-slate-200 text-slate-600'"
        >
          {{
            plugin.favorited
              ? t("workspacePlugins.tagFavorited")
              : t("workspacePlugins.tagUnfavorited")
          }}
        </span>
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="
            plugin.enabled ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
          "
        >
          {{ plugin.enabled ? t("workspacePlugins.enabled") : t("workspacePlugins.disabled") }}
        </span>
        <span
          v-if="plugin.running"
          class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
        >
          {{ t("workspacePlugins.tagRunning") }}
        </span>
      </div>
    </div>
    <p v-if="plugin.description" class="text-xs text-slate-600">{{ plugin.description }}</p>
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        v-if="plugin.installed"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="setFavorite(plugin)"
      >
        {{ plugin.favorited ? t("workspacePlugins.unfavorite") : t("workspacePlugins.favorite") }}
      </button>
      <button
        v-if="plugin.favorited || isBuiltIn(plugin)"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="setEnabled(plugin, !plugin.enabled)"
      >
        {{ plugin.enabled ? t("workspacePlugins.disable") : t("workspacePlugins.enable") }}
      </button>
      <button
        v-if="plugin.installed && !plugin.running"
        type="button"
        class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="open(plugin)"
      >
        {{ plugin.enabled ? t("workspacePlugins.open") : t("workspacePlugins.enableAndOpen") }}
      </button>
      <button
        v-else-if="plugin.installed"
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="close(plugin)"
      >
        {{ t("workspacePlugins.close") }}
      </button>
      <button
        v-if="plugin.installed"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="openReadme(plugin)"
      >
        {{ t("workspacePlugins.infoAction") }}
      </button>
      <button
        v-if="plugin.installed"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="toggleExpand(plugin)"
      >
        {{ expanded ? t("workspacePlugins.collapseAction") : t("workspacePlugins.expandAction") }}
      </button>
    </div>
    <template v-if="plugin.installed && expanded">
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
            @change="setAutoReload(plugin, ($event.target as HTMLInputElement).checked)"
          />
          {{ t("workspacePlugins.autoReload") }}
        </label>
        <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
          <input
            type="checkbox"
            :checked="plugin.navbar"
            @change="setNavbar(plugin, ($event.target as HTMLInputElement).checked)"
          />
          {{ t("workspacePlugins.navbar") }}
        </label>
        <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
          <input
            type="checkbox"
            :checked="plugin.open_with_workspace"
            @change="setOpenWithWorkspace(plugin, ($event.target as HTMLInputElement).checked)"
          />
          {{ t("workspacePlugins.openWithWorkspace") }}
        </label>
        <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
          <span>{{ t("workspacePlugins.defaultMode") }}</span>
          <select
            class="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[11px]"
            :value="plugin.default_mode"
            :disabled="plugin.is_weblet"
            @change="setDefaultMode(plugin, ($event.target as HTMLSelectElement).value)"
          >
            <option value="dock" :disabled="plugin.is_weblet">
              {{ t("workspacePlugins.modeDock") }}
            </option>
            <option value="solo">{{ t("workspacePlugins.modeSolo") }}</option>
          </select>
        </label>
        <label
          v-if="!isBuiltIn(plugin)"
          class="flex items-center gap-1.5 text-[11px] text-slate-600"
        >
          <input
            type="checkbox"
            :checked="cloneWithData"
            @change="
              setCloneWithData(plugin.plugin_id, ($event.target as HTMLInputElement).checked)
            "
          />
          {{ t("workspacePlugins.cloneWithData") }}
        </label>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-if="!isBuiltIn(plugin)"
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="clone(plugin)"
          >
            {{ t("workspacePlugins.clone") }}
          </button>
          <button
            v-if="isPrivate(plugin)"
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="openSourceDir(plugin)"
          >
            {{ t("workspacePlugins.viewSource") }}
          </button>
          <button
            v-if="isPrivate(plugin) && !plugin.running"
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="deletePlugin(plugin)"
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
  </div>
</template>
