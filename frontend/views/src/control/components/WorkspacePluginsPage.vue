<script setup lang="ts">
// 工作区 → 插件管理：卡片图标/占用/权限标签、原地展开配置表单与授权、说明书单屏、
// 收藏/启停/打开/克隆/删除/查看源码/随工作区启用/默认形态与自动重载。

import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginView } from "@shared/types/PluginView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import PermissionEditorHost from "@src/control/components/PermissionEditorHost.vue";
import PluginReadmeView from "@src/control/components/PluginReadmeView.vue";
import { collectPluginSources, filterPlugins } from "@src/control/plugin-filter";
import type { EnabledFilter } from "@src/control/plugin-filter";
import { formatBytes } from "@src/ui/format";
import { hashTextIconColor, textIconInitial } from "@src/ui/icon";

interface ConfigField {
  key: string;
  title: string;
  description: string;
  type: string;
  options: JsonValue[];
}

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, domain, activeMenu, settingsFocus } = store;

const plugins = ref<PluginView[]>([]);
const searchText = ref("");
const sourceFilter = ref("all");
const enabledFilter = ref<EnabledFilter>("all");
const notice = ref<string | null>(null);
const loading = ref(false);
// 每张插件卡片的「连同数据一起克隆」选项，默认不勾选。
const cloneDataFlags = ref<{ [key: string]: boolean }>({});
// 被 settings/open 定位高亮的插件卡片。
const highlightPluginId = ref<string | null>(null);
// 原地展开的插件卡片；同一时间只展开一张。
const expandedPluginId = ref<string | null>(null);
// 每个插件的配置生效值与 schema。
const pluginConfigs = ref<{ [key: string]: PluginConfig }>({});
const pluginSchemas = ref<{ [key: string]: JsonValue }>({});
// 说明书单屏视图当前展示的插件。
const readmePlugin = ref<PluginView | null>(null);

const sources = computed(() => collectPluginSources(plugins.value));
const filtered = computed(() =>
  filterPlugins(plugins.value, {
    search: searchText.value,
    source: sourceFilter.value,
    enabled: enabledFilter.value,
  }),
);

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    plugins.value = [];
    return;
  }
  loading.value = true;
  try {
    plugins.value = await api.listPlugins(workspaceId);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<unknown>, message?: string): Promise<void> {
  notice.value = null;
  try {
    await operation();
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginView): boolean {
  return plugin.source === "built-in";
}

// 只有工作区私有插件允许删除与查看源码。
function isPrivate(plugin: PluginView): boolean {
  return plugin.source === "local";
}

function setFavorite(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.setPluginFavorite(workspaceId, plugin.plugin_id, !plugin.favorited));
}

function setEnabled(plugin: PluginView, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.setPluginEnabled(workspaceId, plugin.plugin_id, enabled));
}

function setAutoReload(plugin: PluginView, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.setPluginAutoReload(workspaceId, plugin.plugin_id, enabled),
    t(enabled ? "workspacePlugins.autoReloadOn" : "workspacePlugins.autoReloadOff", {
      title: plugin.title,
    }),
  );
}

function setNavbar(plugin: PluginView, navbar: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.setPluginNavbar(workspaceId, plugin.plugin_id, navbar),
    t(navbar ? "workspacePlugins.navbarShown" : "workspacePlugins.navbarHidden", {
      title: plugin.title,
    }),
  );
}

function setOpenWithWorkspace(plugin: PluginView, next: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.setPluginOpenWithWorkspace(workspaceId, plugin.plugin_id, next),
    t(next ? "workspacePlugins.openWithWorkspaceOn" : "workspacePlugins.openWithWorkspaceOff", {
      title: plugin.title,
    }),
  );
}

function setDefaultMode(plugin: PluginView, next: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.setPluginDefaultMode(workspaceId, plugin.plugin_id, next as PluginMode));
}

function setCloneWithData(pluginId: string, checked: boolean): void {
  cloneDataFlags.value = { ...cloneDataFlags.value, [pluginId]: checked };
}

function clone(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const withData = cloneDataFlags.value[plugin.plugin_id] === true;
  void run(async () => {
    const cloned = await api.clonePlugin(workspaceId, plugin.plugin_id, withData);
    notice.value = t(withData ? "workspacePlugins.clonedWithData" : "workspacePlugins.cloned", {
      id: cloned.plugin_id,
    });
    cloneDataFlags.value = { ...cloneDataFlags.value, [plugin.plugin_id]: false };
  });
}

function deletePlugin(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspacePlugins.confirmDelete", { title: plugin.title }))) {
    return;
  }
  void run(async () => {
    await api.deletePlugin(workspaceId, plugin.plugin_id);
    notice.value = t("workspacePlugins.deleted", { title: plugin.title });
  });
}

function openSourceDir(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.openPluginSourceDir(workspaceId, plugin.plugin_id));
}

function open(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    if (!plugin.favorited) {
      await api.setPluginFavorite(workspaceId, plugin.plugin_id, true);
    }
    if (!plugin.enabled) {
      await api.setPluginEnabled(workspaceId, plugin.plugin_id, true);
    }
    const workspace = selectedWorkspace.value;
    if (workspace !== null && !workspace.open) {
      await api.openWorkspace(workspaceId);
    }
    await api.openPlugin(workspaceId, plugin.plugin_id);
  });
}

function close(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.closePlugin(workspaceId, plugin.plugin_id));
}

// 解析 meta.config 的扁平 schema 为可渲染字段列表。
function parseSchema(schema: JsonValue | undefined): ConfigField[] {
  if (typeof schema !== "object" || schema === null || Array.isArray(schema)) {
    return [];
  }
  const fields: ConfigField[] = [];
  for (const [key, raw] of Object.entries(schema as { [key: string]: JsonValue })) {
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
      continue;
    }
    const definition = raw as { [key: string]: JsonValue };
    const type = typeof definition["type"] === "string" ? definition["type"] : "string";
    const title =
      typeof definition["title"] === "string" && definition["title"].length > 0
        ? definition["title"]
        : key;
    const description =
      typeof definition["description"] === "string" ? definition["description"] : "";
    const options = Array.isArray(definition["enum"]) ? (definition["enum"] as JsonValue[]) : [];
    fields.push({ key, title, description, type, options });
  }
  return fields;
}

function configFields(pluginId: string): ConfigField[] {
  return parseSchema(pluginSchemas.value[pluginId]);
}

async function loadConfig(plugin: PluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || !plugin.configurable) {
    return;
  }
  try {
    const info = await api.getPluginConfig(workspaceId, plugin.plugin_id);
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: info.config };
    pluginSchemas.value = { ...pluginSchemas.value, [plugin.plugin_id]: info.schema };
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function configValue(pluginId: string, key: string): JsonValue | undefined {
  const config = pluginConfigs.value[pluginId];
  if (config === undefined) {
    return undefined;
  }
  return config[key];
}

function stringValue(pluginId: string, key: string): string {
  const value = configValue(pluginId, key);
  if (typeof value === "string") {
    return value;
  }
  if (value === null || value === undefined) {
    return "";
  }
  return String(value);
}

function numberValue(pluginId: string, key: string): number | string {
  const value = configValue(pluginId, key);
  if (typeof value === "number") {
    return value;
  }
  return "";
}

function booleanValue(pluginId: string, key: string): boolean {
  return configValue(pluginId, key) === true;
}

async function saveConfigValue(plugin: PluginView, key: string, value: JsonValue): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const current = pluginConfigs.value[plugin.plugin_id] ?? {};
  const next: PluginConfig = { ...current, [key]: value };
  try {
    notice.value = null;
    const saved = await api.setPluginConfig(workspaceId, plugin.plugin_id, next);
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: saved };
    notice.value = t("workspacePlugins.configSaved", { title: plugin.title });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function onStringChange(plugin: PluginView, key: string, raw: string): void {
  void saveConfigValue(plugin, key, raw);
}

function onNumberChange(plugin: PluginView, field: ConfigField, raw: string): void {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return;
  }
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed)) {
    return;
  }
  const value = field.type === "integer" ? Math.trunc(parsed) : parsed;
  void saveConfigValue(plugin, field.key, value);
}

function onBooleanChange(plugin: PluginView, key: string, checked: boolean): void {
  void saveConfigValue(plugin, key, checked);
}

function onEnumChange(plugin: PluginView, field: ConfigField, raw: string): void {
  let selected: JsonValue = raw;
  for (const option of field.options) {
    if (String(option) === raw) {
      selected = option;
      break;
    }
  }
  void saveConfigValue(plugin, field.key, selected);
}

function enumOptions(field: ConfigField): string[] {
  if (field.options.length > 0) {
    return field.options.map((item) => String(item));
  }
  return ["", "true", "false"];
}

function toggleExpand(plugin: PluginView): void {
  if (expandedPluginId.value === plugin.plugin_id) {
    expandedPluginId.value = null;
    return;
  }
  expandedPluginId.value = plugin.plugin_id;
  if (plugin.configurable) {
    void loadConfig(plugin);
  }
}

function openReadme(plugin: PluginView): void {
  readmePlugin.value = plugin;
}

function pluginById(pluginId: string): PluginView | null {
  for (const plugin of plugins.value) {
    if (plugin.plugin_id === pluginId) {
      return plugin;
    }
  }
  return null;
}

const listener = (event: string): void => {
  if (event === "plugins-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "plugins") {
    void refresh();
  }
});

// 滚动到指定插件卡片；列表渲染完成后执行。
async function scrollToPlugin(pluginId: string): Promise<void> {
  await nextTick();
  const node = document.querySelector(`[data-plugin-id="${pluginId}"]`);
  if (node instanceof HTMLElement) {
    node.scrollIntoView({ behavior: "smooth", block: "center" });
  }
}

watch(
  settingsFocus,
  (focus) => {
    if (focus === null || focus.workspace_id !== selectedWorkspaceId.value) {
      return;
    }
    highlightPluginId.value = focus.plugin_id;
    expandedPluginId.value = focus.plugin_id;
    void refresh().then(async () => {
      const plugin = pluginById(focus.plugin_id);
      if (plugin !== null) {
        await loadConfig(plugin);
      }
      await scrollToPlugin(focus.plugin_id);
    });
  },
  { immediate: true },
);

onMounted(() => {
  store.pushListeners.add(listener);
  void refresh();
});

onBeforeUnmount(() => {
  store.pushListeners.delete(listener);
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspacePlugins.title") }}</h2>
        <p class="text-xs text-slate-500">
          {{
            t("workspacePlugins.desc", {
              name: selectedWorkspace?.name ?? t("common.notSelectedWorkspace"),
            })
          }}
        </p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="refresh"
      >
        {{ t("workspacePlugins.refresh") }}
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-wrap items-center gap-2">
      <input
        v-model="searchText"
        class="w-64 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400"
        :placeholder="t('workspacePlugins.searchPlaceholder')"
      />
      <select
        v-model="sourceFilter"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      >
        <option value="all">{{ t("workspacePlugins.allSources") }}</option>
        <option v-for="source in sources" :key="source" :value="source">{{ source }}</option>
      </select>
      <select
        v-model="enabledFilter"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      >
        <option value="all">{{ t("workspacePlugins.allStates") }}</option>
        <option value="enabled">{{ t("workspacePlugins.enabled") }}</option>
        <option value="disabled">{{ t("workspacePlugins.disabled") }}</option>
      </select>
      <span class="text-[11px] text-slate-500">
        {{
          t("workspacePlugins.count", {
            shown: filtered.length,
            total: plugins.length,
          })
        }}
      </span>
    </div>
    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspacePlugins.loading") }}</p>
    <p v-else-if="plugins.length === 0" class="text-xs text-slate-400">
      {{ t("workspacePlugins.emptyDir") }}
    </p>
    <p v-else-if="filtered.length === 0" class="text-xs text-slate-400">
      {{ t("workspacePlugins.emptyFilter") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="plugin in filtered"
        :key="plugin.plugin_id"
        :data-plugin-id="plugin.plugin_id"
        class="flex flex-col gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
        :class="[
          highlightPluginId === plugin.plugin_id ? 'ring-2 ring-sky-400' : '',
          plugin.installed ? '' : 'opacity-70',
        ]"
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
            {{
              plugin.favorited ? t("workspacePlugins.unfavorite") : t("workspacePlugins.favorite")
            }}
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
            {{
              expandedPluginId === plugin.plugin_id
                ? t("workspacePlugins.collapseAction")
                : t("workspacePlugins.expandAction")
            }}
          </button>
        </div>
        <template v-if="plugin.installed && expandedPluginId === plugin.plugin_id">
          <div
            class="flex flex-col gap-2 rounded border border-slate-200 bg-white p-3"
            data-plugin-section="config"
          >
            <p class="text-[11px] font-medium text-slate-700">
              {{ t("workspacePlugins.configTitle") }}
            </p>
            <p v-if="!plugin.configurable" class="text-[11px] text-slate-500">
              {{ t("workspacePlugins.noConfig") }}
            </p>
            <div
              v-for="field in configFields(plugin.plugin_id)"
              :key="field.key"
              class="flex flex-col gap-0.5"
            >
              <label class="text-[11px] text-slate-700">{{ field.title }}</label>
              <p v-if="field.description.length > 0" class="text-[10px] text-slate-500">
                {{ field.description }}
              </p>
              <input
                v-if="field.type === 'boolean'"
                type="checkbox"
                :checked="booleanValue(plugin.plugin_id, field.key)"
                @change="
                  onBooleanChange(plugin, field.key, ($event.target as HTMLInputElement).checked)
                "
              />
              <select
                v-else-if="field.options.length > 0"
                class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
                :value="stringValue(plugin.plugin_id, field.key)"
                @change="onEnumChange(plugin, field, ($event.target as HTMLSelectElement).value)"
              >
                <option v-for="option in enumOptions(field)" :key="option" :value="option">
                  {{ option }}
                </option>
              </select>
              <input
                v-else-if="field.type === 'number' || field.type === 'integer'"
                type="number"
                class="w-40 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
                :value="numberValue(plugin.plugin_id, field.key)"
                @change="onNumberChange(plugin, field, ($event.target as HTMLInputElement).value)"
              />
              <input
                v-else
                type="text"
                class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
                :value="stringValue(plugin.plugin_id, field.key)"
                @change="
                  onStringChange(plugin, field.key, ($event.target as HTMLInputElement).value)
                "
              />
            </div>
          </div>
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
                :checked="cloneDataFlags[plugin.plugin_id] === true"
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
              v-if="selectedWorkspaceId !== null"
              :workspace-id="selectedWorkspaceId"
              :plugin-id="plugin.plugin_id"
            />
          </div>
        </template>
      </div>
    </div>
    <PluginReadmeView
      v-if="readmePlugin !== null && selectedWorkspaceId !== null"
      :key="readmePlugin.plugin_id"
      :workspace-id="selectedWorkspaceId"
      :plugin-id="readmePlugin.plugin_id"
      :title="readmePlugin.title"
      @close="readmePlugin = null"
    />
  </section>
</template>
